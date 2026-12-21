# Getting Started

## Installing

### Homebrew (macOS and Linux)

```sh
brew install shivangp76/tap/spares
```
This installs `spares`, `spares_server`, and the prebuilt web app (served automatically from Homebrew's `share/spares/frontend` without setting `frontend_dir`). You can run the local server in the background with `brew services start spares`.

### Prebuilt releases

Download the archive for your platform (`spares-<target>.tar.gz` for Linux or macOS, `x86_64` or `aarch64`) and the prebuilt web app (`spares-frontend-dist.tar.gz`) from [GitHub Releases](https://github.com/shivangp76/spares/releases):
- `spares`: the CLI
- `spares_server`: the host
- `dist/` (from `spares-frontend-dist.tar.gz`): the static web app files

Place `spares` and `spares_server` somewhere on your `PATH` (such as `~/.local/bin`), and extract `spares-frontend-dist.tar.gz` to a directory to point `frontend_dir` (or `SPARES_FRONTEND_DIR`) at (see [Starting the server](./getting_started.md#starting-the-server)). If `frontend_dir` is unset, `spares_server` also checks `../share/spares/frontend` relative to the binary.

### Building from source

spares needs Rust 1.94 or later. Install the CLI and server (setting `LIBSQLITE3_FLAGS` because `cargo install --git` does not load the repository's `.cargo/config.toml`, and FSRS retrievability queries need SQLite math functions):
```sh
LIBSQLITE3_FLAGS="-DSQLITE_ENABLE_MATH_FUNCTIONS" cargo install --locked --git https://github.com/shivangp76/spares spares_cli spares_server
```
They go in `~/.cargo/bin`, which rustup puts on your `PATH`. The web app (and the standalone `spares_frontend` launcher for the dev server and image occlusion editor) is built from a clone of the repository, with its submodules (see [Starting the server](./getting_started.md#starting-the-server)):
```sh
git clone --recurse-submodules https://github.com/shivangp76/spares.git
```

What rendering notes needs depends on the parser:
- "typst": nothing, since Typst is built into `spares_server`. Installing it with `--no-default-features` leaves Typst out, and Typst notes then render with the `typst` CLI (it also leaves out the "markdown-language-tools" parser).
- "markdown": pandoc (3.12.1 or later for the web app's HTML cards) and LaTeX.
- "latex-note": LaTeX.

Platform notes:
- **Linux:** rendering runs in `bubblewrap` (`sudo apt install bubblewrap` on Debian/Ubuntu; on Ubuntu 24.04+, ensure AppArmor allows unprivileged user namespaces for `bwrap`, or set `sandbox = "none"` under `[render]` in `host.toml` on a trusted single-user machine). Building the web app needs Bun, `clang`, `llvm` (for `llvm-ar`), and `unzip`. For CLI review, install `mpv` for audio clips and `wl-clipboard` (Wayland) or `xclip`/`xsel` (X11) for copying file paths.
- **Windows:** native Windows is not supported (rendering relies on Unix sandboxing, and notes embed POSIX paths shared with a Linux sync server). Run spares in **WSL2** (e.g. Ubuntu or Debian) following the Linux steps; clipboard copying automatically uses `clip.exe`, and installing `wslu` (`wslview`) lets CLI review open PDFs and pages in Windows.

To update a release install, replace the binaries and `dist/` with the newer release archives. To update a source install, run the same `cargo install` command again, then run `git pull --recurse-submodules` in the clone and rebuild the web app.

## Reference documentation

This manual covers how to set spares up and use it. Settings, note and cloze syntax, and how each part works are documented on the code, as API docs. Open them with:
```sh
cargo doc --workspace --no-deps --document-private-items --open
```
When this manual names an item such as `spares_core::parsers::NoteSettings`, search for it there. Every command's options are in `spares <command> --help`.

## Creating a parser (optional)

Spares ships with 3 main parsers: "markdown", "typst", and "latex-note" (plus the opt-in "markdown-language-tools"). To create a custom variant with its own template directory and note folder without writing Rust, add a parser backed by a built-in base (`spares parser add --name latex-math --base latex-note`, or set a base parser on the Parsers page; then run `spares parser template latex-math` to scaffold its template). To implement a brand-new markup parser in Rust, see `spares_core::parsers::impls`.

## Starting the server

spares runs as a *host*: one `spares_server` with a root directory (`SPARES_ROOT`, by default `~/.local/share/spares`) that holds its settings (`host.toml`), its accounts, and each account's collection in `users/<id>/`. Your machine is a host with one account and signups closed. Create it once, with your account:
```sh
spares host init --user your-name
```

For the web app, either extract `spares-frontend-dist.tar.gz` from a release, or build its files in your clone of the repository (which requires Bun, and LLVM with WebAssembly support — Homebrew LLVM on macOS; `clang` and `llvm` on Linux):

```sh
(cd spares_frontend/frontend && bun install --frozen-lockfile && bun run build)
```

In the generated `host.toml`, set `frontend_dir` to the absolute path of the extracted `dist` directory (or `spares_frontend/frontend/dist`). Start the host:

```sh
spares_server
spares login            # in another terminal: the CLI's device token for this host
```
Then open the web app at the host's address (`http://127.0.0.1:8080`, or `bind` in `host.toml`) and log in with the same name and password. On the Review page of an empty collection, **Getting started** offers a first note in Markdown, Typst or LaTeX, or sample notes (tagged `sample`): choose **Markdown**, edit its cloze, and choose **Create and review**. Settings in the web app lists the devices logged in with `spares login`, and logs out one you lost (as `spares logout` on it would). `spares host --help` lists the admin's commands, which work on the root directly: adding accounts, resetting passwords, making device tokens (`spares host token <user> --scope all|sync|read`, including read-only tokens for scripts and dashboards), limits and backups.

### Running on a remote server (optional)

On a Debian/Ubuntu VPS, `scripts/setup_vps.sh` does all of the following, and also sets up the service, the web app and HTTPS. Run `sudo bash setup_vps.sh --root <your local SPARES_ROOT> --account <your name> --local-home <your local home dir> --domain <domain>` on the server (or `--tailscale` instead of `--domain`, to reach it only over your tailnet), then follow the steps it prints. It creates a host at the same root as yours, so the paths notes name images by work on both, with your account (asking for its password). Re-running it with no arguments updates the server.

On macOS and Linux (including WSL2 on Windows), `spares deploy init <server>` does it all from your machine instead: it builds spares here and installs it on a fresh VPS (`setup_vps.sh --bundle`, so the server needs neither the memory to build it nor GitHub), sets up your machine for two-way sync (below), uploads your database and closes the server's public ports, leaving Tailscale. A 512 MB server is enough with `--no-latex`, if you have no markdown or LaTeX notes. Install Tailscale on your machine and phone, and zig and cargo-zigbuild (`brew install zig` on macOS, or from [ziglang.org](https://ziglang.org/download/) / your package manager on Linux, plus `cargo install --locked cargo-zigbuild`), first. If your machine can't reach the server's address (an IPv6-only server), `spares deploy cloud-init` prints a script for the provider's cloud-init field that puts the server on your tailnet, and `init` then takes its Tailscale name. `spares deploy update` updates the server. [Deploying a sync server](./deploying.md) goes through it step by step, including creating the server on Vultr.

#### Two-way sync

Notes can be edited and reviewed both on your machine and on the server (e.g. from your phone), and synced like Anki and AnkiWeb. Your machine's host syncs its copy of your collection with the server's as one of your devices: the server's copy is the *upstream*, the root of the collection's sync chain, which gives every other copy its replica number. Log your machine's host in to it once:
```sh
spares sync login https://<the server>
```
It gets a sync-only device token there, enrolls this copy (your machine keeps `0`, the laptop's number), and sets `url`, `token` and `replica` in the `[sync]` table of your collection's `config.toml`, which keeps this machine's own settings (see [Settings](./getting_started.md#settings)). `spares sync logout` undoes it.

A phone's browser can be a replica too, with a copy of its own: see [Keeping a copy on this device](./getting_started.md#keeping-a-copy-on-this-device). It gets its number from the root, also when it uses your machine's host, which relays its sync to the server.

Then `spares sync cloud` exchanges changes both ways, and images, audio and image occlusions either side lacks. An image occlusion's image or clozes file replaced on one side, under the same name, replaces the other side's, the newer one winning, and the notes naming it are rendered again. The first sync, or any sync after the two sides can no longer be merged, has to replace one side's database with the other's; the command says why and asks which (or pass `--full-upload` / `--full-download`). With `sync.interval_minutes`, your host also syncs in the background, and the web app it serves has a Sync button.

A sync merges notes both sides changed: changes to different lines, tags and fields are combined, and reviews from both sides are kept. A note whose same lines were changed on both sides keeps your machine's text and is tagged `sync-conflict`; resolve it on the Conflicts page (on your machine, on a device with a local copy, or on the server's web app) or with `spares sync conflicts`. A note deleted on one side and edited on the other is kept. A change can still be undone after a sync, which sends the undo at the next sync, unless that sync brought a change to the same note or card from the other side. Live notes are read-only in the web app, since their text comes from files on your machine. How sync works, and why, is documented on `spares_core::sync` (`cargo doc -p spares_core --document-private-items --open`).

Some limitations:
- Without the [notes repository](./workflows.md#notes-as-a-git-or-jj-repository), a note file you edit while a sync runs can be overwritten if the sync changes that note. With it, nothing is lost.

#### Rendering locally

To keep a remote server's compute low, render Typst notes on your own machine and let web clients compile their cards. Before syncing the database, `spares sync cloud` copies to `sync.remote_host` over SSH:

- the stored copies of the files Typst cards read (render assets), which web clients compile them with, but not those of images and audio, which the sync gives the server itself;
- your templates (the collection's [settings](./getting_started.md#settings) come with the sync itself);
- every file that rendering recorded your notes as reading, such as preambles, figures and pandoc defaults, to the same paths relative to the server's home directory, so the server can render notes edited there. A file is only known once a note reading it has been rendered locally;
- the rendered cards of markdown and LaTeX notes, only if the server has no pandoc and LaTeX (`setup_vps.sh --no-latex`). Otherwise the server renders them itself after the sync, and again when your templates or the files they read change.

It first asks the server where your collection is, and checks over SSH that `remote_host` reaches that collection (the server's machine, as the user it runs as), that it is in the same directory as yours (uploaded media uses portable `spares-media/` paths, while external preambles and figures referenced outside `media/` use absolute paths), and that your home directory leads to the server user's (`setup_vps.sh --local-home`, which `spares deploy` passes). `spares sync cloud --dry-run` runs these checks and lists what would be copied, without copying or syncing anything. On the server:

- `render_browser_parsers` is `false` in its `config.toml` (one of the settings of each machine, which `spares sync cloud` never sends; your `[sync]` table, with its token, never leaves your machine). Parsers that render in the browser (such as "typst") are then not compiled on the server, and their cards' raw files are not written. Web clients compile these cards themselves. Keep this setting on where you render before syncing, since rendering is what records the files the notes read (figures, preambles, ...).
- Set `RAYON_NUM_THREADS=1` when starting `spares_server`, so generating note files cannot use every core while reviews are being served.
- Every render runs in a sandbox (`sandbox-exec` on macOS, bubblewrap on Linux; see `spares_core::render`): it reads only the system's directories, your collection's directory and the directories in `read_dirs` under `[render]` in `host.toml`, and has no network. List there what your templates import from outside the collection, such as your preambles. LaTeX runs without shell escape.

#### Markdown notes on the web

Rendering a Markdown note also writes an HTML file, which the web app shows instead of the PDF. It needs pandoc 3.12.1 or later; see `spares_core::parsers::impls::markdown` for when the PDF is shown instead and how to style the HTML.

#### Keeping a copy on this device

A browser can keep the whole collection, so the web app works without a connection: reviewing, searching, statistics, and adding and editing notes and tags, with undo. The device schedules cards itself, so a card rated Again comes back after its step. It syncs with the server as your machine does. It needs the server to be reached over HTTPS (or at `localhost`), and storage the page can use, which private windows don't have.

Each account keeps its own offline database and downloaded files in this browser. Logging out keeps unsynced edits for the next time that account logs in. Stopping a copy removes only the current account’s copy.

1. On an iPhone or iPad, add the web app to the Home Screen and open it from there: Safari deletes a website's storage after 7 days without a visit, but not a Home Screen app's.
2. In **Settings → This Device**, choose **Keep a Copy on This Device**. The device registers with the server under the name shown (up to 37 devices), downloads the collection, and then the rendered cards, the files Typst cards read, and [Weavon](https://github.com/weavon/weavon), a rewrite of pandoc, for Markdown cards (about 2 MB to download and 6 MB of storage, shared across accounts on this host).
3. From then on, every page uses the copy, online or not. The navbar shows **Offline** when the server can't be reached, and how many changes haven't been synced.

The copy syncs when the app opens, when it is hidden or closed, when the connection comes back, 30 seconds after the last change (and every 15 minutes while the app stays open), and with the **Sync** button.

- Typst cards compile on the device. Other notes changed there are rendered by the server after the next sync. Until then, Markdown cards show from their own text, with their clozes hidden and their image occlusions drawn by the device, converted on the device by Weavon as the server does with pandoc, though without the Lua filters, stylesheets, templates and includes the web defaults file names, or its options Weavon doesn't take. Weavon follows pandoc 3.14, so a card can differ slightly from the server's render until it replaces it. LaTeX cards show as they were last rendered, or as their note's text.
- Images, audio and image occlusions can be added offline too: the device keeps them, and sends them to the server at the next sync. Until then, Typst and Markdown cards and audio play them from the device. It also keeps the server's image occlusions, so they can be edited offline.
- Insert image occlusions from a note's editor: the device sends one to the server along with a note that has it, so the Image Occlusion page, for notes written elsewhere, isn't available on the device.
- Images dragged from a web page by their address, and the notes repository need the server, so they work only online.
- Logging out keeps the copy and its files: it stops syncing until you log in to its server again.
- Other tabs use the copy through the tab that opened it, and one of them takes it over, by reloading, once that tab is closed. If the browser pauses that tab in the background, the others say so: switch to it, or close it.
- If the copy and the server can no longer be merged, for example after `spares sync cloud --full-upload`, **Sync** asks which to keep: download the server's collection, dropping the changes made on the device, or upload the device's, which makes your machine and other devices download it.
- Notes the device's syncs couldn't merge are on its **Conflicts** page, which the badge next to **Sync** opens.
- **Stop Keeping a Copy**, in the same place, sends the device's changes, removes it from the server's devices, and deletes the copy. Offline, it can delete the copy without sending them; the device then stays on the server's list of devices, to remove there once online.
- A device that lost its copy without that, for example because the browser deleted its storage, stays on the server's list of devices, below. **Remove** it there (or with `spares sync devices remove`) to free its place for another device.

Notes created on the device get ids that follow your machine's newest note, with a letter of the device's own: after `hbp`, the first device's next note is `hbpg`. How it works is documented on `spares_core::sync` (More replicas) and `spares_wasm`.

### Migration (optional)

To move everything over from Anki on the same machine, close Anki and run:
```sh
spares migrate --profile --dry-run   # what it would import, and the settings it would set
spares migrate --profile             # or --profile "User 1", if Anki has several
```
It only reads Anki's files. From another machine or a phone, export from Anki with **File → Export… → Anki Collection Package (.colpkg)**, with media, and import the file in the web app (**Import** on the Notes page, where **Preview** says what it would import first) or with the CLI. Single decks (`.apkg`) work the same way:
```sh
spares migrate --apkg collection.colpkg
spares migrate --apkg deck.apkg
# or:
spares import deck.apkg
```

What comes over:

- **Notes**: Basic, Reversed, Typed, Cloze and Image Occlusion, with their images, audio and tags, and the day they were created. A deck becomes a tag (`Languages::French` is `Languages:French`).
- **Cards**: their review history, the day each is due, desired retention, flags, and whether they are suspended or buried. A card reset in Anki is new, with its past reviews kept.
- **Deck options**: a [preset](concepts.md#scheduling) for the tag of each deck with options or limits of its own: daily limits, steps, orders and sibling burying. A subdeck with its parent's options shares its preset.
- **Settings of the whole collection**, from a profile or a `.colpkg`: FSRS parameters, the longest interval, leeches, easy days, the longest answer time and how new cards mix with reviews, from the deck options most cards use; and the day's start, the learn ahead limit, the timebox and load balancing, from Anki's preferences.

Settings you have already set in spares are never changed; the import lists the ones Anki has other values for, and what it couldn't carry over. Pass `--no-settings` to leave all of them out. A due date kept from Anki stays until the card's next review, even when you reschedule for new FSRS parameters, unless `reschedule_moved_cards` is on. A collection can be up to 1 GB with its media; export a larger one a deck at a time.

Pass `--no-history` to import every card as new (it keeps its flag, and stays suspended or buried), or `--tag <name>` to tag every imported note. Both Anki's default export (`collection.anki21b`) and "Support older Anki versions" packages work. The notes become Markdown notes showing what Anki showed: Anki's `{{c1::...}}` clozes become spares clozes (a number written twice is one card), MathJax becomes `$...$`, and text Markdown would read as markup is escaped. Importing the same deck again leaves out the notes it imported before, and one undo takes back a whole import. Note types with more than two card templates are imported as a front and a back, and the import's warnings say which notes it skipped and why. To migrate directly from a live Anki database and link notes for ongoing two-way sync via AnkiConnect, run `spares migrate --adapter anki` (see `spares migrate --help`).

## Adding notes

Spares ships with a CLI to interact with the server. Its documentation can be found by running `spares --help`.

A new collection has no parsers. Add the ones your notes use before creating notes with the CLI (the web app's first note, from **Getting started** on the Review page, adds its parser itself):
```sh
spares parser add --name markdown
spares parser add --name typst
spares parser add --name latex-note
```

The CLI also provides an import functionality to add notes in bulk. For example, using the "markdown" parser, we can create a file called `notes.md` with the following contents:
```md
<!--- spares: start --->

<!--- # tags: geology, oceans --->
<!--- spares: note start --->
# Oceans

- The 5 oceans in the world are:
    - {{ [Pacific][li] }}
    - {{ Atlantic }}
    - {{ Indian }}
    - {{ Southern }}
    - {{ Arctic }}
<!--- spares: note end --->

<!--- # tags: geology, oceans --->
<!--- # keywords: Pacific Ocean --->
<!--- spares: note start --->
# Pacific Ocean

- The deepest point in the Pacific Ocean is {{the Mariana Trench}}

<!--- spares: note end --->

<!--- spares: end --->
```

We can import this file with the following command:
```sh
spares import --parser markdown ./notes.md
```
(See `spares import --help` for more options)

In the web app, **Import** on the Notes page does the same: pick the files (or zips of shared notes), and the parser and other options, and it shows what the import would add, update and delete before importing. Undo reverts the whole import.

## Linked Notes

Note the usage of `[Pacific][li]` in the first note. This is a linked note. The keyword "Pacific" will be searched for across all other notes and the note with the closest match will be linked in that note document. In this case, the second note has the keyword "Pacific Ocean". Since this is the only other note, this is the closest match. This linking will be done when notes are rendered (see below).

## Typed answers

Add the cloze key `t` to type a card's answer before flipping it, like Anki's `{{type:cloze:Text}}`:
```md
The capital of France is {{[t] Paris}}.
```
The comparison options (`t:ci`, `t:nc`, `t:m`) and the rest are on `spares_core::parsers::TypeAnswer`.

## Rendering notes

You can render notes with the following command. This will create the following files for each note:

- The note's text file.
- The note's rendered file. For the markdown parser, this is a pdf file.
- For each card:
    - The card's text file.
    - The card's rendered file. For the markdown parser, this is a pdf file.

```sh
spares note generate --render
```

The note's text file will also contain the linked notes. The exact syntax of these files can be modified in the parser.

### Settings

The collection's settings (daily limits, learning steps, FSRS, the review order and its presets, leeches, goals, easy days, and the rest documented on `spares_core::config::SparesExternalConfig`) are kept in the collection and sync with it, so every device shares them. Change them on the **Settings** page of the web app, as a form for the common ones or as TOML for all of them, or with `spares config`:

```sh
spares config show                               # as written, comments included (--all: every value in effect)
spares config get queue.review_order
spares config set new_cards_daily_limit 15
spares config set queue.review_order '"retrievability"'
spares config unset learning_steps               # back to the default
spares config edit                               # in $VISUAL or $EDITOR
```

A device that keeps a copy changes them offline too, and the change syncs. When two devices change the same setting before syncing, the later change wins; changes to different settings are combined. Every change can be undone (`spares event undo`, or Undo on the page).

The web app's preferences are kept there too, under `[web]`, so every browser shares them: the note editors' options (Vim keys, line numbers, spelling, brackets, font and size, in `[web.editor]`), the review timer, reading aloud, the tables' columns and how the graph is drawn. Vim keys are kept apart for browsers with a mouse and for touchscreens. A change to them isn't an undoable change, and `spares config unset web.<key>` puts one back to each browser's default. What depends on the screen (page width, zoom, theme, swiping to rate) stays in each browser.

What belongs to one machine stays in its collection's `config.toml` (`config/config.toml` in the collection's directory): the `[sync]` table, `audio_player`, `tts_command` and `render_browser_parsers`. A collection setting written into `config.toml` is an error that names it: set it on the Settings page or with `spares config edit` instead.

### Where files are written

Everything of a collection that can't be recreated is in its directory on the host, `<SPARES_ROOT>/users/<id>/`: the database (`collection.sqlite`, which holds the collection's settings too), `config.toml` (this machine's settings) and the templates in `config/`, images, audio and image occlusions in `media/`, and the notes repository in `notes.git/`. Rendered files (`files/`) and scratch render files live in the host's cache directory (`~/.cache/spares/users/<id>/files/` by default, or `<SPARES_ROOT>/cache/users/<id>/files/` when `SPARES_ROOT` is customized; see `spares_core::collection`). A second host for testing only needs its own `SPARES_ROOT`: nothing is shared with your main one.

## Editing notes

Notes can be edited in the web UI, with `spares note edit`, or by editing their files.

In the web UI, Ctrl+Enter (Cmd+Enter on a Mac) saves a note or creates a new one, and Create and New (Ctrl+Shift+Enter) creates it and starts another with the same parser and tags. A new note starts with the parser and tags of the last one created in that browser, and **New note like this**, by an open note, starts one with that note's parser, tags and keywords. What is typed and not yet saved is kept in the browser, so a reload or a closed tab doesn't lose it: the next time the note, or the new note, is opened, it is restored, or offered if the note changed since.

To edit the files, keep them in a git or jj repository: run `spares vcs init` (or `spares vcs init --jj`), edit, commit, and push to import your changes. See [Notes as a git or jj repository](./workflows.md#notes-as-a-git-or-jj-repository).

## Reviewing

```sh
spares card review
```

## Image Occlusions

Image occlusions are clozes drawn on an image. In the web app, click "Insert image occlusion" in a note's editor. Without the web app, run `spares_frontend image-occlusion`, which opens the editor in your browser, and insert the saved SVG into your note. The syntax is on `spares_core::parsers::image_occlusion`.

## Images

Uploaded images are stored in `media/images/` and inserted with a portable collection-relative path such as `![](spares-media/images/cell-0123456789ab.png)` in Markdown (absolute paths such as `![](/Users/me/media/cell.png)` also work). In the web app, paste or drop an image into a note's editor to upload and insert it, or click "Insert image", which on a phone also offers the photo library and the camera (see `spares_core::api::image`).

## Audio

A link to an audio file (either a portable `spares-media/audio/...` path or an absolute path) is an audio clip. The card shows the link's text, and clients play the clip:
```md
How is "bonjour" pronounced? {{ [listen](spares-media/audio/bonjour-0123456789ab.mp3) }}
```
Which clips play on each side, and the other rules, are on `spares_core::parsers::audio`. To record a clip in the web app, click **Record audio** above a note's editor (see `spares_core::api::audio`). Uploaded `spares-media/audio/` clips sync directly with the host; for external audio files named by absolute path outside `media/`, render the note on the machine that has the clip and then sync so the host gets a copy. The CLI keeps the clips it downloaded in the collection's cache (`audio-clips`), and downloads one again only when it changed on the host.

## Text to speech

The cloze key `tts` reads a cloze aloud with the device's voices, as Anki's `{{tts}}` does. The note setting `tts` reads the rest of the note too:
```md
<!--- # tts: en_US --->
Good morning in French: {{[tts:fr_FR] bonjour}}
```
The value is a language, then optionally a speed and a voice, such as `fr_FR,0.8,Thomas`, or `off`. The web app reads text aloud with the browser's voices, which **Settings** lists and can turn off. `spares card review` uses the `tts_command` of your machine's `config.toml`. The rules are on `spares_core::parsers::tts`.
