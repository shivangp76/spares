# Changelog

All notable changes to Spares are documented in this file.

Spares follows [Semantic Versioning](https://semver.org/) starting with `1.0.0`. Collection databases, account databases, note files, and config files remain forward-compatible across `1.x` releases via automatic SQLite migrations and forward-safe synced settings.

## [Unreleased]

What will be 1.0.0, the initial stable release of Spares — a file-based spaced repetition system built for programmers.

### Core & Parsers
- File-based plain-text notes with built-in parsers for **Markdown**, **Typst**, **LaTeX**, and **Markdown Language Tools** (Japanese/Chinese furigana/ruby readings and offline dictionary lookups), plus config-driven **custom parser variants** (`parser.config` with `{"base": "..."}`, own template directory, and sync across replicas).
- Unified cloze card architecture with automatic numbering, nested clozes, hints, typed answers (`t`), card-level tags, **card-level colored flags** (`0..=7`, matching Anki's 7 colors across core, sync, search `c.flag=...`, CLI, web UI, and `.apkg` import/export), custom prefixes/suffixes, and text-to-speech (`tts`).
- **Portable `spares-media/` paths** stored in notes for uploaded images, audio clips, and image occlusions (backward-compatible with absolute paths).
- **Image occlusion** integrated directly as a cloze type, drawn in the web note editor or standalone editor, and interleaved freely with text clozes.
- **Cross-note keyword linking** with directional relations (`prerequisite`, `dependent`, `related`) across Typst (`#lin(rel: "...")[...]`), Markdown (`[...][li:...]`), and LaTeX (`\li[...]{...}`), plus prerequisite-aware review scheduling and an interactive note graph.
- Sandboxed rendering (`sandbox-exec` on macOS, `bubblewrap` on Linux) with embedded Typst compilation and Pandoc HTML/PDF output.
- Git and Jujutsu (`jj`) notes-repository workflow (`spares vcs init`) for editing notes directly as files.

### Scheduling & Search
- **FSRS** scheduler with built-in parameter optimizer (`spares card optimize`), forward workload simulator (`spares card simulate` and Statistics → Scheduler, comparing candidate retentions with optional per-preset breakdown and plain-FSRS baseline), desired retention, load balancing, easy days, leech handling, sibling burying, daily limits, and tag-based review presets.
- Full search query language with relative dates, review history fields, card flag filters (`c.flag`), link/relation filters, relevance ranking, `--explain`, and synced saved searches.
- Undo/redo event log across note edits, imports, reviews, and settings changes.

### Web App, CLI, & Editor Integration
- **Web app (PWA)** with review interface, CodeMirror editor (with Vim mode, completion, drag-and-drop images, audio recording, image occlusion), statistics, workload simulator and FSRS forecasts, interactive note graph, built-in manual, and **offline local copy** via WebAssembly (`spares_wasm`) + OPFS.
- **CLI** (`spares`) for reviewing, searching, importing/exporting, note/tag management, config editing, and host administration, with automatic server version compatibility warnings (`X-Spares-Version`).
- **Stable CLI JSON output (`--output-format json` / `--json`)** across `note search|get|list|add|edit`, `card search|get|list|edit|leeches|queue|reviews|history|statistics|simulate`, `keyword list|search|ranking|unmatched|duplicate`, `link list`, `tag list|get|add|edit`, and `goal`. Note IDs are formatted as letters (e.g. `"gir"`), timestamps are RFC 3339 UTC strings, and list items are named JSON objects (additive-only evolution across `1.x`):
  - **Notes (`note search|get|list|edit`):** `{ id, parser_id, parser_name, raw_path, rendered_path, data, tags, keywords, card_count, custom_data, created_at, updated_at }` (`note add` wraps `{ notes, event_id }`)
  - **Cards (`card search|get|list|edit|leeches`):** `{ id, note_id, order, parser_name, note_raw_path, front_raw_path, front_rendered_path, back_rendered_path, note_tags, card_tags, keywords, state, state_name, special_state, flag, due, stability, difficulty, desired_retention, stats, custom_data, created_at, updated_at }`
  - **Queue (`card queue`):** `{ total, matching, positions: [{ position, card_id, note_id, card_order, state, state_name, due, note_preview }], held_back, not_shown_total, not_shown, not_in_review }`
  - **Keywords:** `list` → `[{ note_id, keyword }]`; `search` / `ranking` → `{ note_id, matched_keyword, score }` / array; `unmatched` → `[{ note_id, searched_keyword }]`; `duplicate` → `[{ keyword, note_ids }]`
  - **Links (`link list`):** `[{ parent_note_id, linked_note_id, order, searched_keyword, matched_keyword, score, relation }]`
  - **Tags (`tag list|get|add|edit`):** `{ id, name, description, query, auto_delete, reschedule, created_at, updated_at }`
  - **Goals (`goal`):** `[{ name, date, learned_by, retention, days_to_learned_by, days_to_date, parts, presets, minutes_per_day }]`
- **Neovim plugin** (`nvim/`) with tag/keyword completion, link following, and `:SparesLinkRelation` across Markdown, Typst, and LaTeX notes.

### Sync, Hosting, & Migration
- Multi-account self-hosted server (`spares_server`) with two-way merging sync (`spares sync cloud`, `SYNC_PROTOCOL_VERSION = 5`), up to 37 enrolled offline devices (`ID_STEP = 64`), normal sync decoupled from local-only SQLite migrations, forward-safe synced settings, cross-replica conflict resolution (resolve `sync-conflict` notes on the server's web app, laptop, offline local copy, or CLI), and one-command VPS deployment over Tailscale (`spares deploy`, with `spares deploy update --fast` for quick rebuilds without fat LTO), or a container image for self-hosting with Docker (`Dockerfile`, `compose.yaml`).
- Read-only device tokens (`spares host token <user> --scope read`) and extensible account schema (`accounts.sqlite` with nullable `password_hash` and open token scopes).
- Full host backup, restore, and account archive export/import (`spares host backup`, `spares host restore`, `spares host export`, `spares host import`) with format version validation (`backup.json` and `export.json`).
- Direct **Anki `.apkg` import** (`.anki2`, `.anki21`, `.anki21b` with Basic, Reversed, Typed, Cloze, and Image Occlusion notes, media, deck tags, card flags, suspended and buried cards, and review history) in both the CLI (`spares migrate --apkg` / `spares import`) and web UI with a dry-run preview, skipping notes imported before (by Anki guid, kept as `anki-guid`) and undone in one step, plus live AnkiConnect sync and `.apkg` export (with bundled `spares-media/` assets, flags, and suspended and buried cards).
- Shareable zip bundles (`spares note export --share --zip` / `spares import`) with format versioned `manifest.json` preserving parsers, media, tags, and keywords.
- Prebuilt Linux (`x86_64`, `aarch64`, glibc 2.31+) and macOS (`aarch64`, `x86_64`) release binaries, prebuilt web app bundles, and automated Homebrew tap formula updates via GitHub Releases.
- A small idle footprint: `spares_server` closes a collection's database connections (several MB each, for their prepared statements and caches) and stops its Typst workers (about 80 MB each) after 5 minutes without use, even for a collection that stays open to sync automatically, and on Linux gives the heap memory its requests freed back to the system every minute.

### Upgrading from Pre-1.0 Alpha Builds
- Collections and account databases created on or after `2026-11-26` migrate automatically; older alpha databases are refused.
- `SYNC_PROTOCOL_VERSION` is `5` in `1.0.0`; update alpha hosts and syncing devices together.
