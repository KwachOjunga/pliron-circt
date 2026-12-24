# The pliron-circt book

An introduction to pliron-circt, and to hardware synthesis, for complete beginners.
The text is in `src/`, and `src/SUMMARY.md` is the table of contents.

| Script | What it does |
|---|---|
| `./build.sh` | Builds the book into `book/`, with a pinned mdBook, and checks its links |
| `./listings.sh` | Writes `src/listings/` again from the real tools. Needs `make tools` |
| `./vercel-build.sh` | The build on Vercel's own machines, called by `vercel.json` |
| `./deploy.py` | Builds the book here and deploys it to Vercel by hand |
| `./examples/numbers.py` | Works out the numbers in Parts VI to VIII. Needs only Python |
| `./examples/memory.py` | Works out the numbers of the chapters on memory, and draws two of their figures with `figures` |
| `./examples/pum.py` | Compiles an AIG to commands for a DRAM that computes, and checks them. See the chapter "What pliron-circt can do for it" |

## Automatic deployment

Vercel watches the GitHub repository. It deploys the book to the public address when a
change to it reaches `main`, and makes a preview for other branches. No token is needed.
Set it up once:

1. On <https://vercel.com/new>, import the GitHub repository.
2. Set **Root Directory** to `pliron-circt-book`. `vercel.json` there sets everything
   else.
3. Press **Deploy**.

A push that does not change the book is skipped. If the build or the check of the links
fails, the old version stays online.

The listings are not regenerated. After a change to the compiler, run `./listings.sh` and
commit the result.

## Deploying by hand

1. Create a token at <https://vercel.com/account/tokens>.
2. Look at what would be sent. This sends nothing:

   ```bash
   ./deploy.py --dry-run
   ```

3. Deploy to the public address. The script asks for the token and for a
   confirmation:

   ```bash
   ./deploy.py --prod
   ```

Without `--prod` it makes a preview, which Vercel usually shows only to people who are
logged in to the account. `--project` chooses another project name (the default is
`pliron-circt-book`), and `--team` a team. For use without questions, set `VERCEL_TOKEN`
and give `--yes`.

The token is never saved. Keep it out of the repository.
