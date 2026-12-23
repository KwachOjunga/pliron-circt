# The pliron-circt book

An introduction to pliron-circt, and to hardware synthesis, for complete beginners.
The text is in `src/`, and `src/SUMMARY.md` is the table of contents.

| Script | What it does |
|---|---|
| `./build.sh` | Builds the book into `book/`, with a pinned mdBook, and checks its links |
| `./listings.sh` | Writes `src/listings/` again from the real tools. Needs `make tools` |
| `./deploy.py` | Builds the book and deploys it to Vercel |

## Deploying to Vercel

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
