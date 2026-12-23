#!/usr/bin/env python3
"""Builds the book and deploys it to Vercel.

    export VERCEL_TOKEN=...          (or type it when asked)
    pliron-circt-book/deploy.py                a preview
    pliron-circt-book/deploy.py --prod         the public address

Create a token at https://vercel.com/account/tokens. The script reads it from
the environment or asks for it. It never saves or prints it.

Only Python 3 is needed, not Node.js or the Vercel program: the script uses
Vercel's REST API. It uploads the finished HTML, so nothing is built on Vercel.
"""

import argparse
import concurrent.futures
import getpass
import hashlib
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
BOOK = HERE / "book"
# Another address is only for testing the script against a local server.
API = os.environ.get("VERCEL_API", "https://api.vercel.com")
LOCAL = re.fullmatch(r"http://127\.0\.0\.1:\d+", API)


class Failed(Exception):
    """An error to show without a traceback."""


class Vercel:
    def __init__(self, token, team):
        self.token, self.team = token, team

    def request(self, method, path, body=None, headers=None):
        """One API call. Gives the status and the JSON answer."""
        if self.team:
            key = "teamId" if self.team.startswith("team_") else "slug"
            path += ("&" if "?" in path else "?") + urllib.parse.urlencode({key: self.team})
        if isinstance(body, dict):
            body = json.dumps(body).encode()
            headers = {"Content-Type": "application/json"}
        headers = {"Authorization": f"Bearer {self.token}", **(headers or {})}
        for attempt in range(4):
            request = urllib.request.Request(API + path, data=body, headers=headers, method=method)
            try:
                with urllib.request.urlopen(request, timeout=60) as answer:
                    return answer.status, json.loads(answer.read() or b"{}")
            except urllib.error.HTTPError as error:
                text = error.read()
                # A POST that creates something is never repeated blindly.
                repeat = error.code == 429 or (error.code >= 500 and path.startswith("/v2/files"))
                if not repeat or attempt == 3:
                    try:
                        return error.code, json.loads(text)
                    except ValueError:
                        return error.code, {}
            except (urllib.error.URLError, TimeoutError) as error:
                if attempt == 3 or (method == "POST" and not path.startswith("/v2/files")):
                    raise Failed(f"cannot reach Vercel: {error}") from None
            time.sleep(2**attempt)
        raise AssertionError("unreachable")

    def call(self, what, *args, **kwargs):
        status, answer = self.request(*args, **kwargs)
        if status >= 300:
            error = answer.get("error", {})
            message = error.get("message", "no explanation given")
            hint = " Check the token, and --team if the project belongs to a team." if status in (401, 403) else ""
            raise Failed(f"{what} failed ({status}): {message}.{hint}")
        return answer


def book_files():
    """Each file of the built book: its path there, its content, its SHA-1."""
    files = []
    for path in sorted(BOOK.rglob("*")):
        if path.is_file():
            data = path.read_bytes()
            files.append((path.relative_to(BOOK).as_posix(), data, hashlib.sha1(data).hexdigest()))
    if not any(name == "index.html" for name, _, _ in files):
        raise Failed(f"{BOOK} has no index.html")
    return files


def upload(vercel, files):
    unique = {sha: data for _, data, sha in files}

    def one(item):
        sha, data = item
        headers = {"Content-Type": "application/octet-stream", "x-vercel-digest": sha}
        vercel.call("the upload", "POST", "/v2/files", body=data, headers=headers)

    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        for done in concurrent.futures.as_completed([pool.submit(one, i) for i in unique.items()]):
            done.result()


def wait(vercel, deployment):
    path = "/v13/deployments/" + urllib.parse.quote(deployment["id"])
    for _ in range(100):
        state = deployment.get("readyState")
        if state == "READY":
            return deployment
        if state in ("ERROR", "CANCELED", "BLOCKED"):
            raise Failed(f"the deployment ended as {state}: {deployment.get('errorMessage') or 'see the Vercel dashboard'}")
        time.sleep(0.1 if LOCAL else 3)
        deployment = vercel.call("reading the state", "GET", path)
    raise Failed("the deployment is not ready after 5 minutes. See the Vercel dashboard.")


def main():
    parser = argparse.ArgumentParser(description="Build the book and deploy it to Vercel.")
    parser.add_argument("--prod", action="store_true", help="deploy to the public address (default: a preview)")
    parser.add_argument("--project", default="pliron-circt-book", help="the Vercel project (default: %(default)s)")
    parser.add_argument("--team", default=os.environ.get("VERCEL_TEAM"), help="the team's ID or slug, if it is not your personal account")
    parser.add_argument("--yes", action="store_true", help="do not ask before deploying")
    parser.add_argument("--dry-run", action="store_true", help="build and list, but send nothing")
    args = parser.parse_args()

    if API != "https://api.vercel.com" and not LOCAL:
        raise Failed("VERCEL_API may only name a server on 127.0.0.1")
    if subprocess.run([HERE / "build.sh"]).returncode:
        raise Failed("the book did not build, so nothing was deployed")
    files = book_files()
    size = sum(len(data) for _, data, _ in files) / 1e6
    print(f"{len(files)} files, {size:.1f} MB")
    if args.dry_run:
        print("Dry run: nothing was sent.")
        return

    token = os.environ.get("VERCEL_TOKEN") or getpass.getpass("Vercel token (not shown): ")
    if not token.strip():
        raise Failed("no token. Create one at https://vercel.com/account/tokens")
    vercel = Vercel(token.strip(), args.team)

    status, answer = vercel.request("GET", "/v9/projects/" + urllib.parse.quote(args.project, safe=""))
    if status not in (200, 404):
        message = answer.get("error", {}).get("message", "no explanation given")
        raise Failed(f"cannot read the project ({status}): {message}. Check the token, and --team.")
    kind = "production, open to everyone" if args.prod else "preview"
    if status == 200 and not args.prod:
        print(f"This adds a preview to the existing project '{args.project}'. Its public address does not change.")
    elif status == 200:
        print(f"This replaces what the existing project '{args.project}' serves ({kind}).")
    else:
        print(f"This creates the project '{args.project}' ({kind}). Vercel may make a first deployment public.")
    if not args.yes and input("Deploy? [y/N] ").strip().lower() not in ("y", "yes"):
        print("Nothing was deployed.")
        return

    upload(vercel, files)
    body = {
        "name": args.project,
        "files": [{"file": name, "sha": sha, "size": len(data)} for name, data, sha in files],
        # Finished HTML: no framework and nothing to build.
        "projectSettings": {"framework": None, "buildCommand": None, "installCommand": None, "outputDirectory": None},
    }
    if args.prod:
        body["target"] = "production"
    deployment = vercel.call("creating the deployment", "POST", "/v13/deployments?skipAutoDetectionConfirmation=1", body=body)
    deployment = wait(vercel, deployment)
    print(f"Ready: https://{deployment['url']}")
    for alias in deployment.get("alias") or []:
        print(f"       https://{alias}")
    if not args.prod:
        print("Vercel usually shows previews only to people who are logged in. Use --prod for the public address.")


if __name__ == "__main__":
    try:
        main()
    except Failed as error:
        sys.exit(f"deploy: {error}")
    except (KeyboardInterrupt, EOFError):
        sys.exit("\ndeploy: stopped")
