//! `spares deploy`: deploys spares to a VPS as a host with your account, the root of your
//! collection's sync chain, and makes this machine's host's copy (the laptop, replica 0) sync with
//! it as one of your devices. `scripts/setup_vps.sh` does the server's side; this uploads it and
//! runs it there.

mod bundle;
mod init;
mod progress;
mod shell;

use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use bundle::Bundle;
use bundle::Profile;
use bundle::REMOTE_DIR;
use bundle::Server;
use bundle::Target;
use clap::Args;
use clap::Subcommand;
use colored::Colorize;
use miette::Error;
use miette::miette;
use progress::Progress;
use shell::Ssh;
use shell::quote;
use spares_core::config::read_external_config;

use crate::local::LocalEnv as EnvironmentConfig;
use crate::utils::local_timezone;

#[derive(Args, Debug)]
pub(crate) struct DeployArgs {
    #[command(subcommand)]
    pub(crate) command: DeployCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DeployCommands {
    /// First deployment, to a fresh Debian or Ubuntu VPS that `ssh root@<server>` reaches.
    ///
    /// <server> is its IP with your SSH key, or its Tailscale name if it joined your tailnet when
    /// created (needed when this machine cannot reach its address, e.g. an IPv6-only server). It
    /// can be re-run: a server set up before keeps how it is served, --no-system and --no-latex,
    /// unless flags say otherwise. It asks for the sync interval and before replacing the
    /// server's database or closing its ports, unless --interval, --[no-]upload and
    /// --close-ports/--keep-ports answer, so a re-run can go unattended. --check only connects
    /// and says what it would do:
    ///
    /// 1. backs up the database;
    ///
    /// 2. builds spares for the server and runs `setup_vps.sh` there as root, which creates the
    ///    user (with sudo there without a password) and, if needed, prints a link to join your
    ///    tailnet;
    ///
    /// 3. creates the host there, at the same root as this machine's, with your account (asking
    ///    for its password there);
    ///
    /// 4. sets `remote_host` and `interval_minutes` in the [sync] table of config.toml, logs this
    ///    host's copy of your collection in to the server's (`spares sync login`), uploads it
    ///    (`spares sync cloud --full-upload`) and checks that both sides have the same notes;
    ///
    /// 5. closes the server's public ports, leaving only Tailscale (not with --domain or
    ///    --public-url).
    ///
    /// The server is reached over Tailscale unless --domain or --public-url is given, so install
    /// Tailscale on this machine and your phone, logged in to the same account, first.
    ///
    /// On a server you already run, with a reverse proxy of its own: `spares deploy init
    /// you@server --public-url https://spares.example.com --no-system`. To move to another
    /// server, run it against the new one: it logs this host's copy out of the old one (asking
    /// first), which keeps its data.
    Init {
        /// What SSH logs in to: root@<server> for a bare <server>, or <user>@<server> for a user
        /// with sudo there, who then runs spares unless --user says otherwise
        server: String,
        /// The user spares runs as on the server [default: the one SSH logs in as, or yours]
        #[arg(long)]
        user: Option<String>,
        /// Serve over HTTPS at this domain with Caddy, instead of on your tailnet
        #[arg(long, conflicts_with = "public_url")]
        domain: Option<String>,
        /// Served by a reverse proxy you already run, at this https:// address: no Caddy or
        /// Tailscale is set up on the server, and the proxy points at 127.0.0.1:8080 there
        #[arg(long)]
        public_url: Option<String>,
        /// Serve on your tailnet with `tailscale serve`: the default for a new server, and how a
        /// server set up with --domain or --public-url goes back to it
        #[arg(long, conflicts_with_all = ["domain", "public_url"])]
        tailscale: bool,
        /// Skip LaTeX and pandoc on the server, which only markdown and LaTeX notes need. Kept
        /// for later runs
        #[arg(long)]
        no_latex: bool,
        /// Install LaTeX and pandoc on a server set up with --no-latex
        #[arg(long, conflicts_with = "no_latex")]
        latex: bool,
        /// Leave the server's system alone, for one that runs more than spares: no upgrade of
        /// every package, no swap, no journal size limit, and its time zone unchanged (spares
        /// alone runs in yours). Kept for later runs
        #[arg(long)]
        no_system: bool,
        /// Manage the system again on a server set up with --no-system
        #[arg(long, conflicts_with = "no_system")]
        system: bool,
        /// Sync in the background every this many minutes (0 for never), instead of asking
        #[arg(long, value_name = "MINUTES")]
        interval: Option<u64>,
        /// Replace the server's database with this one, without asking
        #[arg(long)]
        upload: bool,
        /// Keep the server's database, without asking
        #[arg(long, conflicts_with = "upload")]
        no_upload: bool,
        /// Close the server's public ports (Tailscale only), without asking
        #[arg(long)]
        close_ports: bool,
        /// Leave the server's ports as they are, without asking
        #[arg(long, conflicts_with = "close_ports")]
        keep_ports: bool,
        /// Only connect and check what init needs (SSH, sudo, the architecture, the service there,
        /// this machine's host), and say how the server would be set up; changes nothing
        #[arg(long)]
        check: bool,
    },
    /// Builds this checkout and installs it on the server (with sudo there, which `init` lets
    /// your user use without a password), upgrading the server's packages and Tailscale first
    /// (not on a server set up with --no-system).
    ///
    /// It removes what the upgrade no longer needs, such as old kernels, and says when the server
    /// needs a reboot to finish it.
    ///
    /// Restart the local server at the same time: the two refuse to sync across database
    /// versions.
    Update {
        /// Compile the server quickly, without link-time optimization across crates: a minute or
        /// two after a change instead of about seven, for a somewhat slower server. The next
        /// update without it installs the fully optimized one again.
        #[arg(long)]
        fast: bool,
    },
    /// Prints a script for the VPS provider's "cloud-init user data" (or "startup script") field.
    ///
    /// It joins the new server to your tailnet as <name>, so `init` can reach it as root@<name>
    /// over Tailscale SSH. Use it when this machine cannot reach the server's address, e.g. an
    /// IPv6-only server and no IPv6 here.
    CloudInit {
        #[arg(default_value = "spares")]
        name: String,
    },
}

pub(crate) async fn handle(args: DeployArgs, env_config: &EnvironmentConfig) -> Result<(), Error> {
    match args.command {
        DeployCommands::Init {
            server,
            user,
            domain,
            public_url,
            tailscale,
            no_latex,
            latex,
            no_system,
            system,
            interval,
            upload,
            no_upload,
            close_ports,
            keep_ports,
            check,
        } => {
            init::init(
                env_config,
                init::InitOptions {
                    server,
                    user,
                    domain,
                    public_url,
                    tailscale,
                    latex: either(latex, no_latex),
                    system: either(system, no_system),
                    interval,
                    upload: either(upload, no_upload),
                    close_ports: either(close_ports, keep_ports),
                    check,
                },
            )
            .await
        }
        DeployCommands::Update { fast } => {
            update(if fast { Profile::Fast } else { Profile::Full }).await
        }
        DeployCommands::CloudInit { name } => {
            cloud_init(&name);
            Ok(())
        }
    }
}

/// A `--x`/`--no-x` pair (clap refuses both): `None` for neither.
fn either(yes: bool, no: bool) -> Option<bool> {
    match (yes, no) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

async fn update(profile: Profile) -> Result<(), Error> {
    let repo = repo_dir()?;
    let config = read_external_config().map_err(|e| miette!("{e}"))?;
    let remote_host = config.sync.remote_host.ok_or_else(|| {
        miette!("sync.remote_host is not set in config.toml. Run `spares deploy init` first.")
    })?;
    let (root, account_id, account) = crate::local::account().await?;
    let ssh = Ssh::new();
    ssh.connect(&remote_host)?;
    if ssh.output(&remote_host, "sudo -n true 2>/dev/null && echo yes || true")? != "yes" {
        return Err(miette!(
            "Your user on {remote_host} can't use sudo without a password. Run `spares deploy \
             init <server>` once, which lets it."
        ));
    }
    let sql = format!(
        "SELECT COUNT(*) FROM user WHERE id = '{}'",
        account_id.replace('\'', "''")
    );
    let has_host = ssh.output(
        &remote_host,
        &format!(
            "sqlite3 {} {} 2>/dev/null || true",
            quote(&root.join("accounts.sqlite").to_string_lossy()),
            quote(&sql)
        ),
    )? == "1";
    if !has_host {
        return Err(miette!(
            "The server has no spares host with your account {account}. Run `spares deploy init \
             <server>`, which creates it."
        ));
    }
    // Timed apart, as the steps take so differently long
    let command = match profile {
        Profile::Full => "update",
        Profile::Fast => "update-fast",
    };
    let progress = Progress::start(command, &["Building", "Uploading", "Installing"]);
    let bundle = Bundle::build(&progress, &repo, &remote_host, profile, || {
        let output = ssh.output(
            &remote_host,
            "uname -m; sed -n 's/^NO_LATEX=//p' /etc/spares/setup.conf",
        )?;
        let mut lines = output.lines();
        Ok(Server {
            target: Target::of_arch(lines.next().unwrap_or_default())?,
            with_pandoc: lines.next() != Some("true"),
        })
    })
    .await?;
    progress.step("Uploading", &format!("to {remote_host}"));
    upload(&ssh, &bundle, &remote_host)?;
    drop(bundle);
    // Kept in step with this machine's, e.g. after moving
    let timezone = local_timezone()
        .map(|zone| format!(" --timezone {}", quote(&zone)))
        .unwrap_or_default();
    progress.step("Installing", &format!("on {remote_host}"));
    let mut command = ssh.command();
    command.args([
        &remote_host,
        &format!(
            "sudo -n bash \"$HOME/{REMOTE_DIR}/setup_vps.sh\" --bundle \"$HOME/{REMOTE_DIR}\"{timezone} \
             --root {} --account {} --account-id {}",
            quote(&root.to_string_lossy()),
            quote(&account),
            quote(&account_id)
        ),
    ]);
    // Closed standard input, so the script never waits on this terminal
    progress.run(command, Some(""))?;
    progress.end_step();
    progress.finish();
    let needs_reboot = wait_for_tailscale_upgrade(&ssh, &remote_host)?;
    // This host's copy needs a token there, after this machine moved into a host
    let url = match config.sync.url.clone() {
        Some(url) => url,
        None => ssh.output(&remote_host, "cat /etc/spares/url")?,
    };
    if config.sync.token.is_none() {
        let base_url = crate::local::local_host(&root).map_err(|e| miette!("{e}"))?;
        let client = crate::local_client()?;
        println!("Logging this host in to {url}…");
        crate::sync::upstream_login(&base_url, &client, &url, &account, None)
            .await
            .map_err(|e| miette!("{e}"))?;
    }
    println!(
        "\n{}",
        "Restart spares_server here too, so both sides run the same version.".yellow()
    );
    if needs_reboot {
        println!(
            "{}",
            format!("Reboot the server to finish its upgrade: ssh {remote_host} sudo reboot")
                .yellow()
        );
    }
    Ok(())
}

/// Waits for the upgrade of Tailscale that `setup_vps.sh` leaves running on `host` (as
/// user@host), which restarts it and so ends SSH connections over the tailnet. Returns whether
/// the server then needs a reboot to finish upgrading.
fn wait_for_tailscale_upgrade(ssh: &Ssh, host: &str) -> Result<bool, Error> {
    const CHECK: &str = "systemctl is-active --quiet spares-tailscale-upgrade && echo upgrading; \
                         test -f /var/run/reboot-required && echo reboot; true";
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut said = false;
    loop {
        // Fails while Tailscale restarts
        match ssh.output(host, CHECK) {
            Ok(output) if !output.contains("upgrading") => return Ok(output.contains("reboot")),
            _ if Instant::now() > deadline => {
                return Err(miette!(
                    "Tailscale on {host} did not finish upgrading in 3 minutes. See `journalctl -u \
                     spares-tailscale-upgrade` there."
                ));
            }
            _ => {
                if !said {
                    println!("Waiting for Tailscale to upgrade on {host}…");
                    said = true;
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }
}

/// Copies `bundle` to [`REMOTE_DIR`] on `server` (as user@host), sending only what changed since
/// the last deploy.
fn upload(ssh: &Ssh, bundle: &Bundle, server: &str) -> Result<(), Error> {
    let sent = ssh.sync(bundle.path(), &format!("{server}:{REMOTE_DIR}"))?;
    #[allow(clippy::cast_precision_loss)]
    let megabytes = sent as f64 / 1_000_000.0;
    println!("Sent {megabytes:.1} MB");
    Ok(())
}

fn cloud_init(name: &str) {
    eprintln!(
        "Create an auth key at https://login.tailscale.com/admin/settings/keys (not reusable, not
ephemeral), put it in place of the placeholder, and paste this into the VPS's cloud-init user
data. Once the server is up, run: spares deploy init {name}
If `ssh root@{name}` is refused, allow root in the \"ssh\" section of your tailnet policy file.
"
    );
    println!(
        "#!/bin/sh
curl -fsSL https://tailscale.com/install.sh | sh
tailscale up --ssh --hostname={name} --authkey=TSKEY-PLACEHOLDER"
    );
}

/// The spares repository to build the server from: the one this runs in, or else the one this
/// binary was built from.
fn repo_dir() -> Result<PathBuf, Error> {
    let is_repo = |dir: &Path| {
        dir.join("scripts/setup_vps.sh").is_file() && dir.join("spares_server/Cargo.toml").is_file()
    };
    let current = std::env::current_dir().ok();
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    current
        .iter()
        .flat_map(|dir| dir.ancestors())
        .chain(built)
        .find(|dir| is_repo(dir))
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            miette!("Run this in the spares repository, which it builds the server from.")
        })
}

/// Where `spares deploy` keeps what it downloads and the times of its steps
fn cache_dir() -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))?;
    Some(cache.join("spares-deploy"))
}
