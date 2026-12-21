# Contributing to Spares

## Development Environment

### Code Coverage
```sh
# Generate and open coverage report
cargo llvm-cov --open
```

### Profiling
```sh
# Generate flamegraph
RUST_LOG="info" sudo -E cargo flamegraph --bin spares_server
open flamegraph.svg
```

## Code Style

We follow the Rust community's coding standards. Please run the following before submitting a PR:

```sh
# Format the files you changed
rustfmt +nightly --edition 2024 --config skip_children=true <files>

# Check for common issues
cargo clippy
```

`rustfmt.toml` uses options only nightly rustfmt has (`imports_granularity`, `group_imports`): stable `cargo fmt` ignores them and reformats whole crates. `skip_children` keeps rustfmt from following `mod` into other files. It still formats all of each file you give it, so check what it changed besides your edits (with jj: `jj diff --from 'at_operation(<op before>, @)' --to @`).

The web app (`spares_frontend/frontend`) is formatted with oxfmt, pinned in its `package.json`: `bun run fmt` formats it, and `cargo xtask check` fails on what `bun run fmt:check` finds. `.oxfmtrc.jsonc` says why each option is set; like `rustfmt.toml`, they keep each change to as few lines as possible, so that branches rarely conflict. Markdown (the manual) isn't formatted.

### Compatibility

What an older version of spares wrote keeps working in newer ones, so updating never needs a conversion by hand. The oldest version supported is the baseline of 2026-12-06, which the collection and the accounts migrations each start from (see `spares_core::collection::migrator`):

- **Databases.** A change to the schema or to stored data is a new migration in `spares_core/migrations` (or `spares_server/accounts_migrations`) that converts existing rows. Never edit, squash or delete a migration that is on `main`: sqlx checksums applied migrations, and every database since the baseline has to migrate up from wherever it is.
- **Note files and syntax.** A note that parsed keeps parsing to the same cards, with the same card ids. To change a syntax, accept the old spelling alongside the new one. Older versions refuse a cloze option they don't know (`The key … is not supported`) rather than skip it, since rewriting a cloze's settings (adding its `id:`) would drop it: a replica that receives such a note by sync keeps its text and cards but can't render or edit it until it is updated. So a new option comes in a minor release, which the CHANGELOG says to update hosts in. Note settings they don't know are kept in the note's custom data.
- **Config files.** `config.toml` (this machine's settings) and `host.toml` reject unknown keys, and synced collection settings (`spares_core::settings`) validate new edits strictly while tolerating unknown keys and enum variants already written by newer `1.x` versions across reads, merges, and edits. A renamed key keeps its old name as a `#[serde(alias)]`, and a removed key stays in the struct, accepted and ignored, with a doc comment saying so.
- **Sync.** A host and its devices check each other's `SYNC_PROTOCOL_VERSION` (`spares_core::sync::protocol`), and full syncs also require matching SQLite `schema_version`s (normal syncs are decoupled from local-only migrations such as indexes). Bump the protocol version only for a change that can't be made compatibly, which includes any new field of a synced record and any new kind of synced row: records ignore fields they don't know, so an older replica would push the record back without it. A bump means updating every host and every CLI that syncs together (the CHANGELOG says so), which a new setting in the collection's settings or a new endpoint (`MetaResponse::capabilities` can announce one) avoids. The web app is served by its host, so the two always match.
- **The HTTP API.** `/api/*` is the web app's, which its host serves, so it may change in any release. What scripts can rely on across `1.x` is the CLI's JSON output (`--json`). An API for other programs, such as a browser clipper, would be added beside it, under its own path, with its own token scopes.
- **Code for old data stays.** A fallback that reads what older versions wrote is kept, with a comment naming the version that wrote it. Don't remove it once your own data has been converted.

`spares_core` and `spares_server`'s router also build for the browser, where the web app can keep a copy of the collection. Check that they still do:

```sh
rustup target add wasm32-unknown-unknown
# SQLite's C needs a clang that targets wasm and llvm-ar.
# On macOS, Apple's doesn't: use Homebrew's LLVM (`brew install llvm`):
export CC_wasm32_unknown_unknown=/opt/homebrew/opt/llvm/bin/clang AR_wasm32_unknown_unknown=/opt/homebrew/opt/llvm/bin/llvm-ar
# On Linux, install clang and llvm (`sudo apt install clang llvm`) and export clang / llvm-ar.
cargo clippy -p spares_wasm --target wasm32-unknown-unknown  # spares_core and spares_server's library too
```

There, sqlx is the patched copy in `vendor/` (see `vendor/README.md`).

The web app runs `spares_wasm` (spares in a browser, see its crate docs) in a worker, for a device that keeps a copy of the collection (`src/local`). `bun run build` builds it first, with the command below, which sets `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown` automatically on macOS (Homebrew LLVM: `brew install llvm`) and Linux (`clang` and `llvm`).

```sh
cargo xtask build-wasm
```

It writes the wasm module and its JS bindings to `spares_frontend/frontend/src/local/pkg`. The `wasm` profile builds it small (LTO, `opt-level = "z"`): about 7.6 MB, 1.75 MB with brotli. Its JS bindings come from `wasm-bindgen-cli-support`, at the version of the `wasm-bindgen` crate, so there is no `wasm-bindgen` CLI to install. When upgrading `wasm-bindgen`, upgrade both (in `spares_wasm/Cargo.toml` and `xtask/Cargo.toml`).

### A scratch host

A host keeps everything in its root directory and reads nothing else of yours, so a scratch host for testing is a temporary root:

```sh
export SPARES_ROOT=$(mktemp -d)
TOKEN=$(echo password1 | spares host init --user test --bind 127.0.0.1:8090 --password-stdin --print-token)
spares_server &                     # serves $SPARES_ROOT on 127.0.0.1:8090
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8090/api/parsers
```

- Give every CLI call both `SPARES_ROOT` and `SPARES_HOST`. Without them, the CLI uses the host you last logged in to, which may be your real one. A wrapper that clears `SPARES_*` variables needs them set again after it.
- `spares host token <user> --root <root>` prints a Bearer token without a password. It **creates a device** in that root's accounts, so never run it with a real root.
- Commands that ask for confirmation (`card optimize --apply`, rescheduling) fail when there is no terminal to ask in: pass `--yes`.
- Set `render_browser_parsers = false`, a top-level key of `users/<id>/config/config.toml` (not `host.toml`), as on a server. Otherwise the host renders Typst notes for the browser, and pushes take minutes.

A scratch host from a copy of a real one:

- `host.toml` holds just `bind = "127.0.0.1:<port>"` (and `frontend_dir`, see below). Drop `[render.copy_notes_to]`: it writes outside the root.
- Copy the collection with `sqlite3 -readonly <db> ".backup <copy>"`. Copy `accounts.sqlite` with `cp`: `.backup` fails on it in WAL mode.
- Remove `[sync]` from the copied `users/<id>/config/config.toml` before starting the server. It holds the real upstream's URL and token, and the server syncs on startup. Without `[sync]`, the scratch host is replica 1.
- Copy `render_assets/` too, or Typst cards fail to compile. For the web app alone, copy `media/`, the user's config, and the card sources from its cache into `<root>/cache/users/<id>/cards`, but not `notes/` or `notes.git`.
- Copied notes repositories keep their `origin` and `core.hooksPath` pointing at the real ones. Repoint both and run `spares vcs init --repair-hooks` against the scratch host before any push. jj keeps per-repository config in `~/.config/jj/repos`, so delete the scratch entries afterwards.
- Copy the binaries you run (`cp -c`), so a rebuild can't swap them mid-run.

Sync between hosts is tested with two of them, one the other's upstream (`spares_server/tests/two_hosts.rs`).

An end-to-end test runs a device's copy in headless Chromium, WebKit and Firefox, against a host of its own on an empty collection: setting it up, using it offline, syncing, resolving a conflict, and removing it (see `e2e/local_copy.ts`):

```sh
cd spares_frontend/frontend
bunx playwright-core install chromium-headless-shell webkit firefox  # once
bun run build && bun run e2e
```

`cargo xtask check` runs these with the rest of the checks (see [Checks, the demo's deploy and releases](#checks-the-demos-deploy-and-releases)). To time a broad keyword search on 10,000 notes through the host and through an offline Chromium copy, run this after building the frontend:

```sh
cd spares_frontend/frontend
SPARES_SEARCH_BENCH=1 bun e2e/local_copy.ts chromium
```

Dictionary lookup on the cards of the `markdown-language-tools` parser has an end-to-end test of its own, outside `bun run e2e`, which `cargo xtask check` runs after it. With `SPARES_E2E_SHOTS=<dir>` it saves a screenshot of each step:

```sh
bun e2e/language_tools.ts chromium   # or webkit, firefox
```

Cards shown as HTML are in a sandboxed iframe without `allow-scripts`. WebKit runs no event listeners in it, even ones the app adds from outside ("Blocked script execution in 'about:srcdoc'"), while Chromium and Firefox do. DOM calls from the app, such as `caretRangeFromPoint` or reading the selection, work in all three. So a feature that needs the pointer or clicks on a card gets them from the app's window, with the iframe's `pointer-events: none` while it does (see `src/languageTools/LookupLayer.tsx`).

The parser sits behind spares_core's `language-tools` feature, which the server, the CLI and the browser's build turn on. Check spares without it with `cargo test -p spares_core --lib` (the workspace's tests turn it on) and `cargo check -p spares_server -p spares_cli --no-default-features --all-targets`.

Before blaming a change for an e2e failure, run the suite on `main` too: WebKit and Firefox have failed there on their own.

#### In a jj workspace

A new jj workspace has no `svgedit` submodule checkout (jj leaves an empty directory there), `node_modules` or `src/local/pkg`. `scripts/setup_workspace.sh` clones them from your main checkout, and `target/debug` too, so the first build is incremental:

```sh
scripts/setup_workspace.sh <your main checkout>
cargo build -p spares_server
cd spares_frontend/frontend && bun run build && SPARES_SERVER_BIN=$PWD/../../target/debug/spares_server bun run e2e
```

`svgedit` has to be a real directory: vite rejects a symlinked one. `bun run e2e` uses a temporary root of its own and port 8796, and takes about five minutes.

### Anki packages

The `.apkg` import's tests (`spares_core/src/adapters/impls/anki/apkg_tests.rs`) read packages that Anki made, in `spares_core/tests/fixtures/anki`: every stock note type, with media, flags, suspended, buried and filtered-deck cards and FSRS reviews, in Anki's default format, its "Support older Anki versions" format, and without scheduling; and a collection with deck options and preferences of its own, as `.colpkg` in both formats and as `.apkg`. `make_fixtures.py` there makes them again with Anki's own Python library, which Anki's launcher installs (on macOS, `~/Library/Application Support/AnkiProgramFiles/.venv/bin/python3`); a note added there needs its checks in `apkg_tests.rs`. The tests build packages Anki can't be made to write, such as broken ones, row by row (`LegacyPackage`).

To check that Anki takes the packages spares exports, write one and import it with Anki's library:

```sh
SPARES_APKG_OUT=$SCRATCH/spares.apkg cargo test -p spares_core --lib writes_a_package -- --ignored
"$HOME/Library/Application Support/AnkiProgramFiles/.venv/bin/python3" -I \
  spares_core/tests/fixtures/anki/check_export.py $SCRATCH/spares.apkg
```

`cargo test --release -p spares_core --lib importing_a_large_deck -- --ignored --nocapture` times importing a large deck (`SPARES_APKG_BENCH_NOTES`, 2000 notes with 10 reviews each by default), and `bun e2e/anki_import.ts chromium` imports a package on the Notes page (port 18799, `SPARES_E2E_SHOTS=<dir>` for screenshots).

### The web app in a headless browser

To check a change in the web app, or take screenshots of it, build it into a directory of its own and let a scratch host serve it, instead of starting a second `vite` dev server (that one shares `node_modules/.vite` with yours, and opens a tab):

```sh
cd spares_frontend/frontend
npx tsc -b && npx vite build --outDir "$SCRATCH/dist" --emptyOutDir
# in the scratch host.toml: frontend_dir = "<scratch>/dist"
```

`spares_server` also accepts `SPARES_FRONTEND_DIR` pointing at a built `dist/` directory (while `spares_frontend` uses `SPARES_FRONTEND_SRC_DIR` for the frontend source checkout). For before/after screenshots, build both versions and point `frontend_dir` at a symlink that you switch between them. A lazily loaded page's loading fallback shows only when it is loaded directly: navigating inside the app keeps the old page until the new one is ready.

With Playwright (`playwright-core`, pointing `executablePath` at the headless shell from `bunx playwright-core install chromium-headless-shell`):

- Log in with `page.request.post("/api/auth/login", {data: {user, password}})`, then set localStorage `spares_credentials` to `{accountId, csrfToken, user, schedulerName}`. `schedulerName` must be a real one (e.g. `fsrs`, from `/api/schedulers`), or Statistics fails. Set `spares_vim_keybindings` to `"true"` to test Vim mode (the first load writes it into the collection's `[web.editor]`, see `webPreferences.ts`, so use a scratch host).
- With a Bearer token instead of a password: `extraHTTPHeaders: {authorization: "Bearer …"}` on the context works when the scratch host serves the app itself. Otherwise `page.route("http://app.test/**")` can serve the built files and forward `/api` with the header; then `csrfToken` only needs to be non-empty.
- `page.route` can also fake an API response, to show a state the data can't.
- WebKit keeps OPFS (a device's copy) only in `launchPersistentContext`.
- On macOS, CodeMirror's `Mod` is Cmd: press `ControlOrMeta+Enter`.
- In Vim mode, press Escape twice: the first may only close autocompletion. The editor applies an outside change to its value about a second after typing stops.

The frontend's lint (react-hooks 7) rejects calling setState synchronously in an effect, even through `useEffectEvent`, and reading refs while computing a memoized value. Defer the call with `queueMicrotask`, or dispatch a DOM event (as `useSubmitKeys` does).

### The demo and the README's screenshots

The demo is the web app built with `VITE_SPARES_DEMO=1` (`src/demo.ts`): it has no host, and loads a collection of example notes into the browser's copy (`src/local/demo.ts`, with `load_snapshot` in `spares_wasm`). `demo/build.ts` makes that collection on a scratch host of its own, from `demo/notes.ts`, with three months of made-up reviews dated from the build. `cargo xtask deploy-demo` publishes it to GitHub Pages (see [below](#checks-the-demos-deploy-and-releases)), weekly so that cards stay due.

To build it and try it, from anywhere in the repository:

```sh
cargo xtask demo         # builds dist-demo/ and serves it at http://127.0.0.1:8798/spares/
cargo xtask demo --dev   # vite's dev server instead, which reloads as the app changes
```

It makes the collection again (about two minutes, most of it rendering) only when there is none, when it is over a week old, or when `demo/notes.ts`, `demo/build.ts` or the migrations changed since. Otherwise it rebuilds only the app, keeping the collection. `--fresh` makes it again anyway, `--app` keeps it, `--open` opens a browser tab and `--port` changes the port; `demo/run.ts` has the details. The demo's dev server keeps its prebundled dependencies in `node_modules/.vite-demo`, so it doesn't disturb a dev server of the app. Then, in `spares_frontend/frontend`:

```sh
bun e2e/demo.ts                              # Chromium, WebKit and Firefox, about a minute each
```

After a change to a page the README shows, take its screenshots again, from anywhere in the repository (it needs cwebp: `brew install webp`):

```sh
cargo xtask screenshots              # builds the demo as `cargo xtask demo` does, then docs/screenshots/*.webp
cargo xtask screenshots --only graph # one of them; --fresh, --app and --no-build as demo/screenshots.ts says
```

It runs only by hand, not in CI. Afterwards it checks the README against what it took: it fails if the README shows a screenshot it doesn't take, and names any file in `docs/screenshots` the README doesn't show. A new screenshot goes in `DESKTOP` in `demo/screenshots.ts` and in the README together. Commit the README and `docs/screenshots` together too.

`cargo xtask deploy-demo` runs `bun run build-demo` instead, which always builds both the app and the collection into `dist-demo/` (it needs `cargo build -p spares_cli -p spares_server` first). `bun demo/serve.ts dist-demo` serves a build as GitHub Pages does. Markdown notes in the demo avoid characters pdflatex can't typeset, such as `α` or `²`, and subscripts (`H~2~O`) inside clozes, which a hidden cloze's highlighting can't hold: their PDFs are rendered too, though the demo leaves them out. The comment at the top of `demo/notes.ts` lists what the collection shows, and each feature's note says so in a comment above it, so check there before adding a note for a feature.

### Checks, the demo's deploy and releases

These run on the maintainer's machine, not in GitHub Actions. `.github/workflows/checks.yml` runs the checks only on pull requests from forks, and when run by hand (`gh workflow run checks.yml`), the one way left to test on Linux (bubblewrap renders).

```sh
cargo xtask check                       # the checks, in this checkout (--browsers, --no-e2e)
cargo xtask check-rev [rev]             # the checks on a commit (@- by default), in the CI workspace
cargo xtask check-rev --browsers "chromium webkit firefox" --force main@origin
cargo xtask deploy-demo [--no-push] [rev]   # build, test and publish the demo (main@origin by default)
cargo xtask release [--dry-run] v1.2.3 [rev]   # binaries, web app, GitHub Release, Homebrew formula
```

The checks are those `checks.yml` runs: the Rust workspace's tests and clippy, without `language-tools` too, spares_wasm's build for wasm, the web app's unit tests, lint and `tsc -b`, then the end-to-end tests (`bun run e2e`, `e2e/language_tools.ts` and `e2e/anki_import.ts`) in Chromium, or the browsers `--browsers` (or `SPARES_CI_BROWSERS`) names. `cargo xtask check-rev` runs them on a commit in the CI workspace, a jj workspace named `spares-ci` in `~/.cache/spares-ci/workspace` (`SPARES_CI_HOME`), which nothing else edits, so the commit is checked as it is. A run that finds no workspace there creates it and deletes it afterwards, so it builds from scratch; one that was there already is kept, with its builds, for the next run (`scripts/ci/in_workspace.sh` says how to make one). It remembers the trees that passed, so checking one again is instant; logs are in `~/.cache/spares-ci/logs`. One run happens at a time, and others wait.

**The push gate.** After `scripts/ci/install_push_gate.sh` (once per clone), a push that would move `main`, with `jj git push` or `git push`, first runs `cargo xtask check-rev` on the commit it moves `main` to, and fails if the checks fail. jj doesn't run git hooks, so the gate is the `git` jj runs (`git.executable-path` in the repository's jj config); `scripts/ci/push_gate.sh` explains it. Pushes of other branches, and fetches, go straight through. A full run takes 10 to 20 minutes, so where commands have a time limit (an agent's shell), run `cargo xtask check-rev <rev>` first, in the background, then push. `SPARES_PUSH_UNCHECKED=1 jj git push …` skips the checks when `main` must move now.

**The demo** is published as the only commit of the `gh-pages` branch, which Pages serves (Settings → Pages → Source: Deploy from a branch, `gh-pages`, `/`). The maintainer's laptop rebuilds it weekly with a launchd job, which also runs the checks in all three browsers on `main@origin`.

**Releases.** `cargo xtask release v1.2.3` checks that every crate and the web app are at 1.2.3, runs the checks on the commit (it must be on GitHub's `main`), builds the CLI and server for macOS (arm64, x86_64) and Linux (x86_64, aarch64, glibc 2.31 and newer, with cargo-zigbuild), the web app's bundle and `SHA256SUMS.txt`, then makes the tag and the GitHub Release with `gh`, and for a stable version updates the formula in `shivangp76/homebrew-tap`. `--dry-run` only builds, into `~/.cache/spares-ci/release/<tag>`. It needs zig and cargo-zigbuild (`brew install zig`, `cargo install --locked cargo-zigbuild`).

### Clock-dependent tests

A study day ends at `day_starts_at` (4 AM by default), not at midnight. Tests take the hour from `queue::tests::day_starts_at()` and dates from `helpers::study_date`, and a test that needs a time later the same day uses `queue::tests::local_midday()`.

To run the tests at another local time, set `TZ` to a POSIX offset that makes it that time now. The sign is inverted: `TZ=XXX-1:47:30` is UTC+1:47:30. Both chrono's `Local` and SQLite follow it. The offset is the target time minus the current UTC time, wrapped to ±12 hours; check it with `TZ=… date`. Times worth a run are 23:05, 23:52, 23:59:20, 00:00:05, 00:30, 03:52, 03:59:20, 04:00:05 and 04:30. Compute each offset right before its run of `cargo test -p spares_core --lib`.

### On an iPhone in the iOS Simulator

Without the Simulator app, `xcrun simctl` (with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` if the active developer directory is the command-line tools) boots a device, opens URLs (`simctl openurl`; a distinct URL such as `?tab=2` opens a second tab) and takes screenshots (`simctl io booted screenshot`). `safaridriver` can't reach simulators. To drive Safari, talk to the Web Inspector socket (`lsof -aU -c launchd_sim | grep webinspectord_sim`) with its binary-plist RPC:

- A page takes one inspector session, so keep one process holding it, logging the console and running evaluations.
- `Runtime.evaluate` ignores `awaitPromise`: store a result on `window` and poll for it. It does accept `emulateUserGesture`.
- Stub `window.confirm` and `alert` first: native dialogs block evaluation. Errors thrown in evaluated code have the stack `@`, so wrap the code in try/catch.
- Edit a CodeMirror editor through its view (`.cm-content`'s `cmTile.view.dispatch`), never through `innerText`.
- To go offline, stop the proxy the device reaches the host through: Safari never fires `online` afterwards. `simctl privacy grant` kills Safari.
- The device's copy is under the simulator's `…/FileSystem/spares/.opaque/`, as SQLite after a 4096-byte header.

### Weavon, pandoc in the browser

[Weavon](https://github.com/weavon/weavon) rewrites pandoc in Rust, with a WebAssembly build a sixth of pandoc.wasm's size. Devices that keep a copy convert Markdown cards with it, from the `weavon` package pinned in the web app's `package.json`; a build with `SPARES_MARKDOWN_CONVERTER=pandoc` ships pandoc.wasm of the server's version instead, as before. Since v0.3.0 it can also replace pandoc 3.14 for the server's renders, as a `pandoc` first on its `PATH`; the maintainer's laptop host runs it so since 2026-12-13. `scripts/weavon_eval/README.md` has the status, what still differs, and the scripts that compare it with pandoc on a corpus and make a page to review the differences.

## Documentation

Document things where they are implemented, so the docs change with the code:

- Settings: on their fields in the settings' structs (`spares_core::config`; where they are kept: `spares_core::settings`), and note and cloze settings on `NoteSettings`, `ClozeSettings` and `ClozeGroupingSettings`.
- Syntax and behavior of a feature, and the reasons for a design: in the module docs of the code that implements it, e.g. `spares_core::sync` and `spares_core::ids`.
- Command-line options: in the doc comments of the clap structs, which become `spares <command> --help`.
- Profiling builds: use `--profile profiling` (inherits `release` with `debug = true`) when generating flamegraphs so default release binaries stay compact.

The manual, in `spares_frontend/frontend/src/manual`, is for guides that walk through several parts at once, and for self-contained pages like the comparison with Anki. The web app shows it under Manual, and its help popups link to its sections, which `src/help/pages.test.ts` checks exist. A new page is added to `MANUAL_PAGES` in `src/help/pages.ts`. It points to the API docs for details, which are built with:

```sh
cargo doc --workspace --no-deps --document-private-items --open
```

Many documented modules are private to their crate, so `--document-private-items` is needed to see them. Tag non-Rust code blocks in doc comments (` ```md `, ` ```toml `, ` ```sh `, ` ```text `), or `cargo test` runs them as Rust doctests.

## Submitting Changes

1. Ensure all tests pass (`cargo xtask check`)
2. Format your code
3. Update documentation if needed
4. Commit your changes with a descriptive message
5. Push to your fork
6. Create a Pull Request

### Pull Request Guidelines

- Provide a clear description of the changes
- Reference any related issues
- Include tests for new features or bug fixes
- Update documentation as needed
- Keep PRs focused and manageable in size

## Issue Reporting

When reporting issues:
- Provide detailed steps to reproduce
- Include relevant logs or error messages
- Specify your environment (OS, Rust version, etc.)

## Feature Requests

For feature requests:
- Explain the problem you're trying to solve
- Describe your proposed solution
- Provide use cases or examples
- Consider potential impacts on existing features

## Questions?

Feel free to:
- Open an issue for questions
- Join our community discussions
- Contact the maintainers directly

Thank you for contributing to Spares!

## Design Inspiration

These are some websites that were used for inspiration, listed in no particular order.

- <https://github.com/arctic-hen7/forne>
- <https://github.com/alfredholmes/TeXNotes>
- <https://zettelkasten.de/overview/>
- <https://natemeyvis.com/on-ankis-database/>
- <https://github.com/open-spaced-repetition/fsrs4anki/wiki/ABC-of-FSRS>
- <https://github.com/open-spaced-repetition/fsrs4anki/wiki/Spaced-Repetition-Algorithm:-A-Three%E2%80%90Day-Journey-from-Novice-to-Expert>
- <https://github.com/open-spaced-repetition/fsrs4anki-helper/wiki>
- [Anki SRS Algorithm Explained with code](https://juliensobczak.com/inspect/2022/05/30/anki-srs/)
- [Nielsen srs mathematics](https://cognitivemedium.com/srs-mathematics)
- [Anki CLI](https://github.com/lervag/apy) (not too relevant)
- [Rust CRUD API tutorial](https://medium.com/@raditzlawliet/build-crud-rest-api-with-rust-and-mysql-using-axum-sqlx-d7e50b3cd130)
- <https://github.com/ankidroid/Anki-Android/wiki/Database-Structure>
