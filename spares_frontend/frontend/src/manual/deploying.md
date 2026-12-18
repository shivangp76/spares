# Deploying a sync server

This sets up a small VPS as a spares host with your account, that your phone (or any browser) reviews on, kept in two-way sync with your laptop: your laptop's host syncs its copy of your collection with the VPS's as one of your devices. It was first done on Vultr's cheapest plan (512 MB, 10 GB, IPv6 only, $2.50/month) on 2026-10-14, from a Mac. The server is only reachable over [Tailscale](https://tailscale.com); nothing is open to the internet.

Two parts do the work:
- `spares deploy` runs on the laptop, in the repo. It builds spares for Linux from that checkout, uploads it with rsync, and sets up both sides. It shows each step as it goes and the time each took at the end.
- `scripts/setup_vps.sh` runs on the server (`spares deploy` uploads and runs it). It installs spares, creates the host with your account, and sets up a systemd service, swap, the sandbox renders run in (bubblewrap) and Tailscale's HTTPS.

The server never builds anything or downloads from GitHub, so it needs neither the memory to compile spares nor IPv4.

## What you need first

On the laptop (macOS, Linux, or Windows via WSL2):
0. **A spares host with your account**, running: `spares host init --user <you>`, then `spares_server`, and `spares login` (see Getting Started).
1. **Tailscale**, logged in:
   - macOS: `brew install tailscale && sudo brew services start tailscale && sudo tailscale up`, then open the link it prints.
   - Linux: `curl -fsSL https://tailscale.com/install.sh | sh && sudo tailscale up`, then open the link it prints.
   - Windows (WSL2): install Tailscale on Windows (with WSL2 mirrored networking) or inside WSL2, logged in to the same tailnet, so `ssh root@spares` works from WSL2.
2. **The cross-compiling tools:** `zig` (`brew install zig` on macOS, or from <https://ziglang.org/download/> / your Linux package manager) and `cargo install --locked cargo-zigbuild`. `spares deploy` adds the Rust target itself and pins glibc 2.31 so builds from newer Linux distros run on Debian/Ubuntu VPSs too.
3. **Web app build tools:** `bun` (already needed for development), and LLVM with WebAssembly support (`brew install llvm` on macOS; `sudo apt install clang llvm` on Debian/Ubuntu). A build with `SPARES_MARKDOWN_CONVERTER=pandoc`, which ships pandoc.wasm to devices instead of Weavon, also needs `unzip`.
4. **SSH and rsync:** `ssh` and `rsync` (`sudo apt install openssh-client rsync` on Debian/Ubuntu if missing).

On the phone: the Tailscale app, logged in to the same account.

If you have no Markdown or LaTeX notes (only Typst), pass `--no-latex` below. It skips LaTeX, inkscape and pandoc (about 3 GB), which a 10 GB server has no room for.

## 1. Make the server join your tailnet when it boots

Your laptop may not be able to reach the server's own address (an IPv6-only server, and no IPv6 at home), so the server joins your tailnet itself on its first boot.

1. Create an auth key at <https://login.tailscale.com/admin/settings/keys> → **Generate auth key**. Leave **Reusable** and **Ephemeral** off, then copy the key (`tskey-auth-...`).
2. Run:
   ```sh
   spares deploy cloud-init
   ```
   It prints a short script. Copy it and replace `TSKEY-PLACEHOLDER` with your key.

The name the server gets on your tailnet is `spares`. To use another, pass it (`cloud-init <name>`), and use that name everywhere below.

## 2. Create the server on Vultr

In the Vultr dashboard, click **Deploy** → **Deploy New Server**, then:

| Setting | Choose |
|---|---|
| Type | **Cloud Compute** (shared CPU) |
| Location | One that offers the $2.50 plan. Only some locations do. |
| Plan | **1 vCPU, 0.5 GB, 10 GB, 0.50 TB, $2.50/mo, IPv6 only** |
| Operating system | **Debian 13** (x64) |
| Auto Backups | Off. The laptop has the database and the deploy backs it up. |
| Cloud-Init User-Data | Enable it, and paste the script from step 1 (with your key) |
| SSH keys | None needed. You log in over Tailscale. |
| Server 1 Hostname | `spares` |
| Server 1 Label | `spares` (only shown in Vultr's dashboard) |

Click **Deploy Now**. After a minute or two, the server shows up as `spares` at <https://login.tailscale.com/admin/machines>. If your tailnet already had a device called `spares`, the new one is `spares-1`; use that name below.

**If you forgot the cloud-init script:** open the server in Vultr, copy the root password from its **Overview** page, click **View Console**, log in as `root` (type the password, since pasting often doesn't work there), and run:
```sh
curl -fsSL https://tailscale.com/install.sh | sh
tailscale up --ssh --hostname=spares
```
Type the `https://login.tailscale.com/a/...` link it prints into a browser on the laptop and approve the server.

## 3. Check that the laptop reaches it

```sh
tailscale status        # lists "spares"
ssh root@spares true    # may open a browser tab to approve; approve it
```
If ssh says root isn't allowed, open <https://login.tailscale.com/admin/acls>, add `"root"` to the `users` list in the `"ssh"` section, save, and try again.

## 4. Deploy

Start your local host (`spares_server`), then run, from the repo:
```sh
spares deploy init spares --no-latex
```
It takes 10–15 minutes. What it does, and what it asks:

1. **Backs up your database** next to it, in your collection's directory (`<SPARES_ROOT>/users/<you>/`).
2. **Builds** spares for the server and the web app, and uploads them with `setup_vps.sh` (about 50 MB) to `~/.cache/spares-bundle` on the server. It keeps that copy, so later deploys send only what changed.
3. **Sets up the server** as root: your user (who can use `sudo` on the server without a password), the laptop's time zone, swap, the `spares` service, and Tailscale's HTTPS. It creates a host at the same root as your laptop's, with your account, and **asks for the account's password there**.
   - **The first time on a tailnet**, Tailscale prints a link to enable HTTPS (`https://login.tailscale.com/f/serve?node=...`) and waits. Open it and enable **HTTPS**. **Don't enable Funnel**, which would put the server on the public internet.
4. **Sets up the laptop:** asks **how often to sync in the background** (Enter keeps 15 minutes; `--interval <minutes>` answers for you), and sets `remote_host` and `interval_minutes` in the `[sync]` table of your collection's `config.toml` (keeping the old one as `config.toml.bak` if it changed).
5. **Logs your laptop's host in to the server** (`spares sync login`), with the password you just gave it: it gets a sync-only token there and keeps replica `0`.
6. **Uploads your database** after you confirm (`--upload` or `--no-upload` answers for you), then shows the note, card and review counts on both sides. They should match.
7. **Syncs once**, the normal two-way way.
8. **Offers to close the public ports** with `ufw`, so only Tailscale gets in. Say **yes** (or pass `--close-ports`; `--keep-ports` leaves them). If Tailscale ever breaks, Vultr's **View Console** still works.

Running `init` again is safe if something fails partway: it keeps the server's host and doesn't duplicate settings. It also keeps how the server was set up (`--domain`, `--public-url` or Tailscale, `--no-system`, `--no-latex`, read from the server's `/etc/spares/setup.conf`) unless you pass a flag that changes it, and with `--interval`, `--upload`/`--no-upload` and `--close-ports`/`--keep-ports` it asks nothing, so it can run unattended. `spares deploy init <server> --check` only connects and checks what `init` needs (SSH, `sudo`, the server's architecture and service, your local host), says how the server would be set up, and changes nothing.

## 5. Log in on the phone

With Tailscale on, open the address `init` printed, e.g. `https://spares.tail6814bc.ts.net`, and log in with your account on the server. The web app always talks to the host that serves it.

The phone schedules with the server's default scheduler. If you use another one on the laptop, choose it in **Settings → Review → Scheduler**; the phone keeps that choice when you log in again.

The session lasts a year from its last use, so the phone asks again about as often as it is new.

To use spares on the phone without a connection, add the page to the home screen, open it from there, and in **Settings → This Device** choose **Keep a Copy on This Device** (see [Keeping a copy on this device](./getting_started.md#keeping-a-copy-on-this-device)).

## Day to day

- **Run your local host as before.** `spares_server` syncs with the VPS when it starts, when the laptop wakes, every `sync.interval_minutes`, and 30 seconds after you stop reviewing or editing (`sync.push_delay_seconds`), so you can close the laptop and carry on on your phone. While it is stopped the laptop doesn't sync, and phone reviews wait on the server.
- **Sync now:** `spares sync cloud`. Before syncing, this also copies your templates, settings and the files your notes read to the server, after checking that `remote_host` reaches the collection the server serves. `spares sync cloud --dry-run` lists what it would copy.
- **Conflicts** (both sides changed the same lines of a note) are tagged `sync-conflict`; go through them with `spares sync conflicts`, or on the Conflicts page of the web app (on the server, your machine, or a phone keeping a local copy).
- **Update the server** after changing spares: `spares deploy update`, then restart the local host, so both run the same version. You never log in to the server yourself: it reaches it over SSH (Tailscale's), and installs there with `sudo`. A phone that keeps a copy loads the new web app the next time it opens it online, before it syncs. It builds the web app and connects to the server while it compiles, and uploads only the files that differ from the last deploy (mostly part of the binary). Compiling takes most of the time, about 7 minutes, as the server is optimized across all its crates at once (fat LTO). `spares deploy update --fast` skips that, so a change rebuilds in a minute or two, for a somewhat slower server; the next `update` without it installs the fully optimized one again. It runs unattended, and sets the server's time zone to the laptop's again, e.g. after you move.
- **Log in to the server:** `ssh spares` (your user) or `ssh root@spares`. The service is `spares`: `sudo systemctl status spares`, `sudo journalctl -u spares -f`.

## On the server

| What | Where |
|---|---|
| spares | `/usr/local/bin/spares_server`, service `spares` |
| Web app | `/opt/spares/frontend` |
| The host's root (`SPARES_ROOT`) | `/etc/spares/spares.env`; the same path as on the laptop (`/Users/<you>` or a different `/home/<local>` links to `/home/<you>`) |
| Its settings and accounts | `host.toml` and `accounts.sqlite` in the root; manage with `SPARES_ROOT=<root> spares_server host --help` |
| Your collection | `users/<you>/` in the root |
| `setup_vps.sh`'s arguments, the URL | `/etc/spares/setup.conf`, `/etc/spares/url` |
| The server's own settings (`config.toml`); the collection's are in its database | `users/<you>/config/config.toml` |
| The last deploy's build, which the next one updates | `~/.cache/spares-bundle` |

Spares uses about 15 MB of memory idle and 30 MB while sending the whole database, so 512 MB is plenty. A server that renders Typst notes also runs up to `renders_at_once` Typst workers of about 80 MB each, which stop after 5 minutes without a render. `setup_vps.sh` adds 1 GB of swap for `apt`.

## On a server you already run

A home server, say, with its own reverse proxy (Caddy, nginx) in front of its services, and its system managed by you. Point the proxy at `127.0.0.1:8080` on it, for an address such as `https://spares.example.com`, then run:
```sh
spares deploy init you@server --public-url https://spares.example.com --no-system
```
- **`you@server`**: SSH logs in as your user, who needs `sudo` there (it may ask for its password once), instead of as root. spares runs as that user, unless `--user` says otherwise.
- **`--public-url`**: no Caddy, `tailscale serve` or Tailscale SSH is set up, and no ports are closed; the host is only told its address (`public_url` in `host.toml`), which browsers' requests must come from.
- **`--no-system`**: installs only the packages spares needs and leaves the rest of the system alone: no upgrade of every package or `autoremove`, no Tailscale upgrade, no swap, no limit on the journal's size, and the system's time zone unchanged (spares alone runs in yours, through `TZ` in `/etc/spares/spares.env`).

Both are kept in `/etc/spares/setup.conf`, so `spares deploy update` and a later `init` keep them. `--tailscale` (or `--domain`) replaces `--public-url`, `--system` undoes `--no-system`, and `--latex` undoes `--no-latex`. `remote_host` is set to `you@server`, which may differ from the address the proxy serves.

To keep the data on another disk, make the host's root a symlink to it before deploying (e.g. `~/.local/share/spares` to `/tank/spares`). The service waits for the filesystem the root resolves to (`RequiresMountsFor` in `spares.service`), so it starts only once that disk is mounted.

## Moving to another server

Run `spares deploy init` against the new server, with what it needs. When your laptop's host syncs with the old one, it asks before logging it out of there (`spares sync logout`, which frees its replica there if the old server answers), then logs it in to the new one, uploads your database and sets `remote_host` to the new server. The old server keeps its data and keeps running, no longer synced; delete it once the new one has run for a while. On the phone, open the new address, add it to the home screen and remove the old one.

## Running in a container

If you run your services in containers, the repo's `Dockerfile` and `compose.yaml` run `spares_server` in one instead of the steps above. The image has the server and the web app, and serves both on port 8080. Unlike `spares deploy`, it doesn't set up Tailscale, HTTPS, the laptop's side of the sync or the server's system: put it behind the reverse proxy or VPN you already use.

From a checkout with its submodule (`git clone --recurse-submodules`, or `git submodule update --init` in one you have), on the machine that runs it:
```sh
docker compose build    # compiles spares: 10 minutes or more the first time
docker compose run --rm spares host init --user <you> --bind 0.0.0.0:8080   # asks for a password
docker compose up -d
```
Then open <http://localhost:8080> and log in. The host's root is the volume `spares-data`, mounted at `/data`; `spares host backup` (below) backs it up while it runs.

- **Admin commands** (`spares_server host --help`): those that read the host, such as `backup`, run in the running container (`docker compose exec spares spares_server host backup /data/backups`). Those that change it, such as `add-user`, refuse while it serves: run `docker compose stop`, then `docker compose run --rm spares host add-user <name>`, then `docker compose start`.
- **Markdown and LaTeX notes** need LaTeX and pandoc in the image, which makes it 5 GB instead of 750 MB: set `LATEX: "true"` under `build.args` in `compose.yaml` and build again. Typst notes need neither.
- **A faster server:** `FAT_LTO: "true"` under `build.args` compiles it as `spares deploy` does, with fat LTO. Its link needs more than 10 GB of memory, so the image doesn't by default.
- **Time zone:** set `TZ` (e.g. `TZ=America/New_York docker compose up -d`), as spares counts days in the server's time zone.
- **Over HTTPS:** the port is published on `127.0.0.1` only. Point your reverse proxy at it, and set `public_url` in `host.toml` (in the volume) to the address browsers use, such as `https://spares.example.com`: session cookies are then `Secure`, and the API only answers the web app from that origin.
- **The render sandbox:** renders run in bubblewrap, which needs user namespaces and to mount `/proc`. Docker's default seccomp and AppArmor profiles refuse the first, and its masking of parts of `/proc` the second, so `compose.yaml` lifts all three for this container (`security_opt`). The container logs a warning at start, with bubblewrap's error, if the sandbox still can't run. If every account on the host trusts the others, you can remove `security_opt` and set `sandbox = "none"` under `[render]` in `host.toml` instead.
- **On Ubuntu 23.10 or newer**, which allows user namespaces only to programs an AppArmor profile lets, load the profile in `scripts/apparmor/spares-container` once (`sudo cp scripts/apparmor/spares-container /etc/apparmor.d/ && sudo apparmor_parser -r /etc/apparmor.d/spares-container`), and change `apparmor=unconfined` to `apparmor=spares-container` in `compose.yaml`. It lets this container create user namespaces, without allowing them to every program on the machine.
- **Creating the host without a prompt**, e.g. from an orchestrator: set `SPARES_ADMIN` (the account's name) and `SPARES_ADMIN_PASSWORD_FILE` (a file whose first line is its password, such as a secret), and the first start creates it. `scripts/docker_entrypoint.sh` says more.
- **Syncing your laptop with it:** run `spares sync login <its URL>` on the laptop, which then syncs as `[sync]` in its `config.toml` says. `spares sync cloud` syncs there too, but doesn't copy your templates and the files your notes read, as it copies those over SSH to `sync.remote_host`, which a container has none of. Notes that read such files then render only on the laptop.
- **Updating:** pull or change the checkout, then `docker compose up -d --build`. The server migrates its databases when it starts. Update the laptop at the same time: the two refuse to sync across database versions.

## Multi-user hosting

A single `spares_server` host can serve multiple isolated accounts, each with its own SQLite database, media, and settings under `<SPARES_ROOT>/users/<id>/`. Configuration lives in `<SPARES_ROOT>/host.toml` (documented on `spares_server::host::HostConfig`):

- **Signup policy (`signups`):** `"closed"` (default; only `spares host add-user` creates accounts), `"invite"` (requires a single-use code from `spares host invite`), or `"open"` (self-signup with email verification).
- **Email (`[email]`):** required for `"open"` signups and self-service password resets (`command`, such as `"sendmail -t"`, and `from`). Set `public_url` so emailed links point to your HTTPS address.
- **Limits (`[limits]`):** default per-user storage quota, request rate limit, upload body limits, search timeout, and concurrent renders; override per account with `spares host limits <user>`.
- **Backups and migration:** `spares host backup <dir>` snapshots every account, `accounts.sqlite`, and `host.toml` while the server is running. Stop `spares_server` and run `spares host restore <dir>` (pass `--force` to replace an existing root) to restore a full host from a backup. `spares host export <user>` and `spares host import <archive> <user>` move individual accounts between hosts.

## Troubleshooting

- **The first `update` is slower**: it compiles only after connecting, as it doesn't know the server's architecture yet. `spares deploy` keeps that, the pandoc package and the time of each step in `~/.cache/spares-deploy`. If `~/.cache/spares-bundle` on the server is gone, the next deploy uploads everything again.
- **"No spares host answers at 127.0.0.1:8080"**: the local host isn't running yet (it compiles first), or listens elsewhere (`bind` in its `host.toml`).
- **The phone shows other streaks, or reviews on the wrong day of the heatmap, than the laptop**: the server is in another time zone (VPSs start in UTC), and spares counts days in the server's. Run `spares deploy update` to set it to the laptop's; `timedatectl` on the server shows it.
- **The local server can't reach the VPS**: check that `tailscale status` on the laptop lists `spares`, and that Tailscale is running (`sudo brew services start tailscale` on macOS, `sudo systemctl status tailscaled` on Linux).
- **`spares sync cloud` is refused (401) by your local host**: the CLI has no token for it; run `spares login`.
- **The sync is refused (401) by the server**: the laptop host's token there was revoked; run `spares sync logout`, then `spares sync login` again.
