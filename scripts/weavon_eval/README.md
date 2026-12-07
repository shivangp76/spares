# Weavon as a replacement for pandoc: to revisit

[Weavon](https://github.com/weavon/weavon) is a Rust rewrite of pandoc 3.14, with a CLI that acts as
`pandoc` and a WebAssembly build. These scripts compare it with pandoc the way spares uses pandoc,
and write a page to review the differences on.

## Status (2026-12-07, Weavon v0.3.0)

It can replace pandoc for spares' renders, against pandoc 3.14. Devices use it since 2026-12-07;
hosts still run pandoc. `findings.html` has the details, and the review page shows it with the
data.

- **Host (PDF and HTML renders):** [weavon#3](https://github.com/weavon/weavon/issues/3) is fixed,
  so `render_web_command` (`spares_core/src/parsers/impls/markdown/mod.rs`) reads its `--log` as
  pandoc's: the "Breaks spares" tab is empty (53 documents with v0.2.0). The collection's notes give
  pixel-identical PDFs with the laptop's xelatex defaults file, and spares_core's Markdown tests
  pass with it as `pandoc`. To use it, put a link named `pandoc` to it first on the server's `PATH`
  (`compat/pandoc` does this). Neither the laptop nor the VPS does yet. The VPS's pandoc is 3.12.1,
  so it would also move to 3.14's output.
- **Math:** 99.2% of MathML is identical. weavon#4, weavon#5 and `\tag*` are fixed. Left, all in
  OCR'd books: full-width punctuation in math, `\upbeta`, `\fint` and `\underbar`, which pandoc
  converts and Weavon leaves as TeX (on a host, a card with one shows its PDF).
- **Browser (cards changed on a device):** devices use it, from the `weavon` package pinned in
  `spares_frontend/frontend/package.json` (see below). Its module is a sixth of pandoc.wasm's size
  (2.1 MB against 13.3 MB brotli), and converts a card about 8 times faster in Bun. Since v0.3.0
  its request takes the web defaults file's metadata, variables and writer options. Not yet timed
  on an iPhone.

Re-run the comparison (below) on each Weavon release, and update this status and
`findings.html`.

## Running the comparison

Everything goes in `$WEAVON_EVAL_DIR` (`~/.cache/weavon-eval` by default), outside the repository.

```sh
scripts/weavon_eval/setup.sh [weavon-ref]   # pandoc of the server's version and of Weavon's base, Weavon's CLI and wasm
WEAVON_EVAL_ROOTS=~/notes:~/docs python3 -I scripts/weavon_eval/collect.py   # the corpus
python3 -I scripts/weavon_eval/run.py       # ~6 min for 800 documents, 4 at a time
python3 -I scripts/weavon_eval/analyze.py   # prints a summary, writes report-data.json
(cd spares_frontend/frontend && bun ../../scripts/weavon_eval/bench-wasm.ts)   # browser timings
python3 -I scripts/weavon_eval/build_page.py && open ~/.cache/weavon-eval/review.html
bun scripts/weavon_eval/shoot.ts /tmp   # after changing the page: screenshots, and fails on a script error
```

- `setup.sh` checks out Weavon's latest tag unless given a ref, and needs rustup's stable toolchain
  (it adds the `wasm32-unknown-unknown` target).
- `collect.py` takes the collection's Markdown notes (`$SPARES_ROOT`), `features/` (documents
  written like cards: clozes, the template's raw LaTeX, macros, environments, pandoc's block
  syntax), and every `.md` under `WEAVON_EVAL_ROOTS` (colon-separated, this repository by default;
  skip directories by name with `WEAVON_EVAL_SKIP`). Real Markdown with lots of math finds the
  most. Each unique `$…$` and `$$…$$` span is also converted on its own, in batches of 200.
- `run.py` converts each document with the three converters (`server`, `base`, `weavon`), to HTML
  with the arguments of `render_html` and to LaTeX, with no network (`sandbox-exec` on macOS,
  `bwrap` on Linux). It keeps outputs that are there; delete `out/` after `setup.sh` gets a new
  Weavon.
- `analyze.py` compares `base` with `weavon` (and `server` with `base`, for the version drift). It
  runs spares' reading of the log (`content_loss` and its serde types) in Python on both logs, to
  find cards that would show their PDF instead of HTML.
- The page (`page.html`, `findings.html`): `j`/`k` go through the entries, `x` marks one seen, `r`
  shows an HTML entry rendered side by side, and `1`–`6` switch tabs.

## Weavon in the web app

The web app's build ships Weavon's module (`pandoc-wasm.ts`, `src/local/weavonWasm.ts`), the
`weavon_wasm.wasm` of the `weavon` npm package, which is pinned in
`spares_frontend/frontend/package.json`. A device that keeps a copy downloads it and converts the
Markdown cards of notes changed there with it. It needs Weavon v0.3.0 or later, whose request takes
`metadata` and the writer options. To update it, bump the package (`bun add -d -E weavon@<version>`),
re-run the comparison, and run the test below.

- `SPARES_WEAVON_WASM=<path>` ships another build of the module instead, such as `setup.sh`'s
  (`$WEAVON_EVAL_DIR/target-wasm/wasm32-unknown-unknown/release/weavon_wasm.wasm`).
- `SPARES_MARKDOWN_CONVERTER=pandoc` goes back to pandoc.wasm of the server's version, as before
  Weavon: for a build (`bun run build`) and for `spares deploy`, which builds the web app (it then
  needs `unzip`). A device downloads the module of its build, so the next sync after a deploy
  switches it.

The worker logs how long the module took to compile and start, and each card, at the console's
debug level. On an iPhone, Safari's Web Inspector shows them. To compare, build with
`SPARES_MARKDOWN_CONVERTER=pandoc` and read the same lines for pandoc.

`src/local/weavonWasm.test.ts`, among the web app's unit tests, checks the module against pandoc on
the test cards of `pandocCards.test.ts`, with and without a web defaults file. It compares with
`SPARES_WEAVON_PANDOC`, or `pandoc`, and runs only if that is the pandoc version Weavon follows
(3.14 for v0.3.0):

```sh
cd spares_frontend/frontend
SPARES_WEAVON_PANDOC=~/.cache/weavon-eval/base bun test src/local/weavonWasm.test.ts
```
