# Changelog

All notable changes to Spares are documented in this file.

Spares follows [Semantic Versioning](https://semver.org/) starting with `1.0.0`. Collection databases, account databases, note files, and config files remain forward-compatible across `1.x` releases via automatic SQLite migrations and forward-safe synced settings.

## [1.0.0] - 2026-11-28

Initial stable release of Spares — a file-based spaced repetition system built for programmers.

### Core & Parsers
- File-based plain-text notes with built-in parsers for **Markdown**, **Typst**, **LaTeX**, and **Markdown Language Tools** (Japanese/Chinese furigana/ruby readings and offline dictionary lookups).
- Unified cloze card architecture with automatic numbering, nested clozes, hints, typed answers (`t`), card-level tags, custom prefixes/suffixes, and text-to-speech (`tts`).
- **Image occlusion** integrated directly as a cloze type, drawn in the web note editor or standalone editor, and interleaved freely with text clozes.
- **Cross-note keyword linking** with directional relations (`prerequisite`, `dependent`, `related`) across Typst (`#lin(rel: "...")[...]`), Markdown (`[...][li:...]`), and LaTeX (`\li[...]{...}`), plus prerequisite-aware review scheduling and an interactive note graph.
- Sandboxed rendering (`sandbox-exec` on macOS, `bubblewrap` on Linux) with embedded Typst compilation and Pandoc HTML/PDF output.
- Git and Jujutsu (`jj`) notes-repository workflow (`spares vcs init`) for editing notes directly as files.

### Scheduling & Search
- **FSRS** scheduler with built-in parameter optimizer (`spares card optimize`), forward workload simulator (`spares card simulate` and Statistics → Scheduler, comparing candidate retentions with optional per-preset breakdown and plain-FSRS baseline), desired retention, load balancing, easy days, leech handling, sibling burying, daily limits, and tag-based review presets.
- Full search query language with relative dates, review history fields, link/relation filters, relevance ranking, `--explain`, and synced saved searches.
- Undo/redo event log across note edits, imports, reviews, and settings changes.

### Web App, CLI, & Editor Integration
- **Web app (PWA)** with review interface, CodeMirror editor (with Vim mode, completion, drag-and-drop images, audio recording, image occlusion), statistics, workload simulator and FSRS forecasts, interactive note graph, built-in manual, and **offline local copy** via WebAssembly (`spares_wasm`) + OPFS.
- **CLI** (`spares`) for reviewing, searching, importing/exporting, note/tag management, config editing, and host administration, with automatic server version compatibility warnings (`X-Spares-Version`).
- **Neovim plugin** (`nvim/`) with tag/keyword completion, link following, and `:SparesLinkRelation` across Markdown, Typst, and LaTeX notes.

### Sync, Hosting, & Migration
- Multi-account self-hosted server (`spares_server`) with two-way merging sync (`spares sync cloud`), cross-replica conflict resolution (resolve `sync-conflict` notes on the server's web app, laptop, offline local copy, or CLI), and one-command VPS deployment over Tailscale (`spares deploy`).
- Full host backup, restore, and account archive export/import (`spares host backup`, `spares host restore`, `spares host export`, `spares host import`) with format version validation.
- Direct **Anki `.apkg` import** (`.anki2`, `.anki21`, `.anki21b` with Basic, Reversed, Typed, and Cloze notes, media, deck tags, and review history) in both the CLI (`spares migrate --apkg` / `spares import`) and web UI, plus live AnkiConnect sync and `.apkg` export.
- Shareable zip bundles (`spares share` / `spares import`) preserving parsers, media, tags, and keywords.
- Prebuilt Linux (`x86_64`, `aarch64`) and macOS (`aarch64`, `x86_64`) release binaries and prebuilt web app bundles via GitHub Releases.
