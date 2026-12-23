#!/usr/bin/env python3
"""Checks the built book: each link and anchor inside it must exist, each
chapter must be in SUMMARY.md, and nothing must be left unexpanded."""

import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urldefrag

HERE = Path(__file__).resolve().parent
BOOK = HERE / "book"


class Page(HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.ids, self.links = set(), []
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        link = attrs.get("href") if tag in ("a", "link") else attrs.get("src")
        if link:
            self.links.append(link)


def main():
    errors = []
    # print.html holds all chapters at once, so its links are the others' links.
    names = [p for p in BOOK.rglob("*.html") if p.name not in ("print.html", "toc.html", "404.html")]
    texts = {p: p.read_text(encoding="utf-8") for p in names}
    pages = {p: Page(t) for p, t in texts.items()}
    for path, page in pages.items():
        where = path.relative_to(BOOK)
        if "{{#" in texts[path]:
            errors.append(f"{where}: an include was not expanded")
        for link in page.links:
            if "://" in link or link.startswith(("mailto:", "data:", "javascript:")):
                continue
            target, anchor = urldefrag(unquote(link))
            file = (path.parent / target).resolve() if target else path
            if not file.exists():
                errors.append(f"{where}: no such file: {link}")
            elif anchor and file in pages and anchor not in pages[file].ids:
                errors.append(f"{where}: no such anchor: {link}")
    summary = (HERE / "src/SUMMARY.md").read_text(encoding="utf-8")
    for md in (HERE / "src").rglob("*.md"):
        name = md.relative_to(HERE / "src").as_posix()
        if name != "SUMMARY.md" and not name.startswith("listings/") and f"({name})" not in summary:
            errors.append(f"{name}: not in SUMMARY.md")
    for error in errors:
        print(f"check: {error}", file=sys.stderr)
    print(f"check: {len(pages)} pages, {len(errors)} errors")
    return 1 if errors or not pages else 0


if __name__ == "__main__":
    sys.exit(main())
