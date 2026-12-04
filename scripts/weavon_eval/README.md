# Weavon as a replacement for pandoc: to revisit

[Weavon](https://github.com/weavon/weavon) is a Rust rewrite of pandoc 3.13, with a CLI that acts as
`pandoc` and a WebAssembly build. These scripts compare it with pandoc the way spares uses pandoc,
and write a page to review the differences on.

## Status (2026-12-04, Weavon v0.2.0)

Not a replacement yet. `findings.html` has the details, and the review page shows it with the data.

- **Host (PDF and HTML renders):** pandoc stays. PDFs would be identical, but Weavon's `--log` JSON
  differs from pandoc's in the fields that `render_web_command` reads
  (`spares_core/src/parsers/impls/markdown/mod.rs`). Cards whose log has any raw block, which
  includes every note from the default template, or math Weavon can't convert would show their PDF
  instead of HTML: [weavon#3](https://github.com/weavon/weavon/issues/3).
- **Math:** 98% of MathML is identical. Open: `<mi>` for operators after `|x|^{n}`
  ([weavon#4](https://github.com/weavon/weavon/issues/4)), `\mathds`
  ([weavon#5](https://github.com/weavon/weavon/issues/5)), and `\tag*` (Weavon's own I-MATH-01).
- **Browser (cards changed on a device):** this is where it pays off. Its module is a ninth of
  pandoc.wasm's size (1.7 MB against 11.2 MB brotli), and it starts in about 120 ms against 320 ms
  in Bun. A build with `SPARES_WEAVON_WASM` uses it (see below). Not yet timed on an iPhone.

Revisit when weavon#3–#5 are closed or a new Weavon release is out. Re-run the comparison (below);
once the review page's "Breaks spares" tab is empty and the math regressions are gone, try it on a
host by putting `compat/pandoc` first on the `PATH` of a scratch host. Then update this status and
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

A build with `SPARES_WEAVON_WASM` set to `setup.sh`'s module
(`$WEAVON_EVAL_DIR/target-wasm/wasm32-unknown-unknown/release/weavon_wasm.wasm`) ships it in place
of pandoc.wasm (`pandoc-wasm.ts`, `src/local/weavonWasm.ts`). A device that keeps a copy then
downloads and uses it. Its worker logs how long the module took to compile and start, and each
card, at the console's debug level. On an iPhone, Safari's Web Inspector shows them. To compare,
build without the variable and read the same lines for pandoc.

`src/local/weavonWasm.test.ts` checks the module against the server's pandoc on the test cards of
`pandocCards.test.ts`. It runs only with `SPARES_WEAVON_WASM`, comparing with
`SPARES_WEAVON_PANDOC` (best `$WEAVON_EVAL_DIR/base`):

```sh
cd spares_frontend/frontend
SPARES_WEAVON_WASM=… SPARES_WEAVON_PANDOC=~/.cache/weavon-eval/base bun test src/local/weavonWasm.test.ts
```
