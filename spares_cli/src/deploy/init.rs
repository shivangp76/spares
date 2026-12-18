//! `spares deploy init`: the first deployment, and setting up this machine to sync with it.

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

use colored::Colorize;
use inquire::CustomType;
use miette::Error;
use miette::IntoDiagnostic;
use miette::miette;
use reqwest::StatusCode;
use serde_json::Value;
use spares_core::config::get_data_dir;
use spares_core::config::get_external_config_file;
use spares_core::config::read_external_config;
use spares_core::config::set_sync_values;
use spares_core::sync::run::SyncMode;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::sqlite::SqlitePool;

use super::bundle::Bundle;
use super::bundle::Profile;
use super::bundle::REMOTE_DIR;
use super::bundle::Server;
use super::bundle::Target;
use super::progress::Progress;
use super::progress::without_footer;
use super::repo_dir;
use super::shell::Ssh;
use super::shell::command_exists;
use super::shell::confirm;
use super::shell::pause;
use super::shell::quote;
use super::shell::run;
use super::shell::warn;
use super::upload;
use crate::local::LocalEnv as EnvironmentConfig;
use crate::sync::sync_cloud;
use crate::utils::local_timezone;

pub(super) struct InitOptions {
    /// `[user@]server`: root, or a user with sudo there
    pub(super) server: String,
    pub(super) user: Option<String>,
    pub(super) domain: Option<String>,
    pub(super) public_url: Option<String>,
    pub(super) no_latex: bool,
    pub(super) no_system: bool,
}

/// How the server is served, which decides what `setup_vps.sh` sets up there.
#[derive(Debug, PartialEq, Eq)]
enum Serving {
    /// `tailscale serve`, on the tailnet only
    Tailscale,
    /// Caddy, at this domain
    Domain(String),
    /// A reverse proxy the server's admin runs, at this address
    Proxy(String),
}

impl Serving {
    fn of(domain: Option<String>, public_url: Option<String>) -> Self {
        match (domain, public_url) {
            (Some(domain), _) => Self::Domain(domain),
            (None, Some(url)) => Self::Proxy(url.trim_end_matches('/').to_string()),
            (None, None) => Self::Tailscale,
        }
    }

    fn setup_args(&self) -> Vec<String> {
        match self {
            Self::Tailscale => vec!["--tailscale".to_string()],
            Self::Domain(domain) => vec!["--domain".to_string(), domain.clone()],
            Self::Proxy(url) => vec!["--public-url".to_string(), url.clone()],
        }
    }
}

/// What SSH logs in to for `[user@]server`, the server's address, and whether that is root, who
/// needs no sudo.
fn login_of(server: &str) -> (String, String, bool) {
    match server.split_once('@') {
        Some((user, host)) => (server.to_string(), host.to_string(), user == "root"),
        None => (format!("root@{server}"), server.to_string(), true),
    }
}

#[allow(clippy::too_many_lines)]
pub(super) async fn init(
    env_config: &EnvironmentConfig,
    options: InitOptions,
) -> Result<(), Error> {
    let InitOptions {
        server,
        user,
        domain,
        public_url,
        no_latex,
        no_system,
    } = options;
    let serving = Serving::of(domain, public_url);
    if let Serving::Proxy(url) = &serving
        && !url.starts_with("https://")
    {
        return Err(miette!("--public-url must be an https:// address."));
    }
    let (root, server_host, as_root) = login_of(&server);
    // Commands that need root, as the user SSH logs in as
    let sudo = if as_root { "" } else { "sudo " };
    let me = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .map_err(|_| miette!("USER is not set."))?;
    let home = std::env::var("HOME").map_err(|_| miette!("HOME is not set."))?;
    // spares runs as the user SSH logs in as, unless that is root
    let user = user.unwrap_or_else(|| match root.split_once('@') {
        Some((login, _)) if !as_root => login.to_string(),
        _ => me.clone(),
    });
    let repo = repo_dir()?;
    let data_dir = get_data_dir();
    let db = database_path(&env_config.database_url)?;
    if !db.is_file() {
        return Err(miette!(
            "No database at {}. Create a host with `spares host init`.",
            db.display()
        ));
    }
    let (host_root, account_id, account) = crate::local::account().await?;
    for command in ["ssh", "rsync"] {
        if !command_exists(command) {
            return Err(miette!("{command} is needed."));
        }
    }
    let has_macos_tailscale_app =
        cfg!(target_os = "macos") && Path::new("/Applications/Tailscale.app").is_dir();
    if serving == Serving::Tailscale && !command_exists("tailscale") && !has_macos_tailscale_app {
        warn(
            "Tailscale is not installed here. Install it (https://tailscale.com/download) and log \
             in, as this machine reaches the server over it.",
        );
        if !confirm("Continue anyway?")? {
            return Ok(());
        }
    }
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::from_str(&env_config.database_url).into_diagnostic()?,
    )
    .await
    .map_err(|e| miette!("Failed to open the database: {e}"))?;
    let ssh = Ssh::new();
    let mut steps = vec![
        "Backing up the database",
        "Building",
        "Uploading",
        "Setting up the server",
        "Setting up this machine",
        "Logging in to the server",
        "Uploading the database",
        "Checking",
    ];
    if serving == Serving::Tailscale {
        steps.push("Closing the server's public ports");
    }
    let progress = Progress::start("init", &steps);

    progress.step("Backing up the database", "");
    let backup = data_dir.join(format!(
        "spares-main.before-deploy-{}.sqlite",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    sqlx::query("VACUUM INTO ?")
        .bind(backup.to_string_lossy())
        .execute(&pool)
        .await
        .map_err(|e| miette!("Failed to back up the database: {e}"))?;
    println!("Saved {}", backup.display());

    let bundle = Bundle::build(&progress, &repo, &root, Profile::Full, || {
        // rsync uploads the bundle, before setup_vps.sh installs it. Fresh Debian images lack it.
        let sudo = if as_root { "" } else { "sudo -n " };
        let arch = ssh.output(
            &root,
            &format!(
                "command -v rsync >/dev/null || \
                 {{ {sudo}apt-get update -qq && {sudo}apt-get install -y -qq rsync; }} >&2; uname -m"
            ),
        )?;
        Ok(Server {
            target: Target::of_arch(&arch)?,
            with_pandoc: !no_latex,
        })
    })
    .await?;

    progress.step("Uploading", &format!("to {root}"));
    upload(&ssh, &bundle, &root)?;
    drop(bundle);

    progress.step("Setting up the server", &format!("as {root}"));
    if !no_latex {
        println!("Installing LaTeX takes a while.");
    }
    match &serving {
        Serving::Domain(domain) => println!("Point {domain}'s DNS at the server first."),
        Serving::Tailscale => {
            println!("If it prints a Tailscale link, open it to add the server to your tailnet.");
        }
        Serving::Proxy(url) => {
            println!("Point your reverse proxy for {url} at 127.0.0.1:8080 on the server.");
        }
    }
    let mut args = vec![
        "--user".to_string(),
        user.clone(),
        "--root".to_string(),
        host_root.to_string_lossy().into_owned(),
        "--account".to_string(),
        account.clone(),
        "--account-id".to_string(),
        account_id.clone(),
        "--local-home".to_string(),
        home.clone(),
    ];
    args.extend(serving.setup_args());
    if no_latex {
        args.push("--no-latex".to_string());
    }
    if no_system {
        args.push("--no-system".to_string());
    }
    match local_timezone() {
        Some(zone) => args.extend(["--timezone".to_string(), zone]),
        None => warn("Could not tell this machine's time zone, so the server keeps its own."),
    }
    let args = args
        .iter()
        .map(|arg| quote(arg))
        .collect::<Vec<_>>()
        .join(" ");
    let mut command = ssh.command();
    command.args([
        "-t",
        &root,
        &format!(
            "{sudo}bash \"$HOME/{REMOTE_DIR}/setup_vps.sh\" --bundle \"$HOME/{REMOTE_DIR}\" {args}"
        ),
    ]);
    progress.run(command, None)?;

    let url = ssh.output(&root, "cat /etc/spares/url")?;
    let Some(url_host) = url.strip_prefix("https://") else {
        return Err(miette!("Could not read the server's address."));
    };
    // Where SSH reaches the server: its web address, unless a proxy of the admin's serves that,
    // which may be elsewhere
    let host = match serving {
        Serving::Proxy(_) => server_host.clone(),
        Serving::Tailscale | Serving::Domain(_) => url_host.to_string(),
    };
    println!("The server is at {url}");

    progress.step("Setting up this machine", "");
    let interval = set_up_config(&user, &host)?;

    progress.step("Logging in to the server", "");
    let base_url = crate::local::local_host(&host_root).map_err(|e| miette!("{e}"))?;
    let client = crate::local_client()?;
    wait_for_local_host(&base_url, &client).await?;
    let status: Value = client
        .get(format!("{base_url}/api/sync/status"))
        .send()
        .await
        .into_diagnostic()?
        .json()
        .await
        .into_diagnostic()?;
    if status["sync_url"].as_str() == Some(url.as_str())
        && status["sync_token_set"].as_bool() == Some(true)
    {
        println!("This host's copy syncs with {url} already.");
    } else {
        // Moving to another server: the old one is left as it is, no longer synced
        if let Some(old) = status["sync_url"].as_str()
            && status["sync_token_set"].as_bool() == Some(true)
        {
            if !confirm(&format!(
                "This host's copy syncs with {old}. Log it out of there, to sync with {url} \
                 instead?"
            ))? {
                return Ok(());
            }
            crate::sync::upstream_logout(&base_url, &client)
                .await
                .map_err(|e| miette!("{e}"))?;
        }
        println!("Log in as {account}, with the password you gave the server.");
        crate::sync::upstream_login(&base_url, &client, &url, &account, None)
            .await
            .map_err(|e| miette!("{e}"))?;
    }

    progress.step("Uploading the database", "");
    let user_host = format!("{user}@{host}");
    run(ssh
        .command()
        .args(["-o", "StrictHostKeyChecking=accept-new", &user_host, "true"]))?;
    if confirm("This replaces the server's database with this one. Upload?")? {
        sync_cloud(&base_url, &client, SyncMode::FullUpload)
            .await
            .map_err(|e| miette!("{e}"))?;
    }

    progress.step("Checking", "");
    let here: String = sqlx::query_scalar(NOTE_COUNTS)
        .fetch_one(&pool)
        .await
        .map_err(|e| miette!("{e}"))?;
    // The same path as here: the host there has the same root
    let server_db = spares_core::collection::paths().database();
    let there = ssh.output(
        &user_host,
        &format!(
            "sqlite3 {} {}",
            quote(&server_db.to_string_lossy()),
            quote(NOTE_COUNTS)
        ),
    )?;
    println!("Here:   {here}");
    println!("Server: {there}");
    if here != there {
        warn("They differ. Run `spares sync cloud` and compare again.");
    }
    sync_cloud(&base_url, &client, SyncMode::Normal)
        .await
        .map_err(|e| miette!("{e}"))?;

    if serving == Serving::Tailscale {
        progress.step("Closing the server's public ports", "");
        println!(
            "You reached the server over Tailscale above. This allows only Tailscale in, so SSH \
             to its\npublic address stops working; log in with `ssh {user_host}` instead. If \
             Tailscale ever\nbreaks, use the VPS provider's web console, which can also reset \
             root's password."
        );
        if confirm("Close them?")? {
            let closed = ssh.output(
                &root,
                "command -v ufw >/dev/null || apt-get install -y -q ufw >/dev/null
                 ufw default deny incoming >/dev/null && ufw default allow outgoing >/dev/null
                 ufw allow in on tailscale0 >/dev/null
                 ufw allow 41641/udp >/dev/null  # direct Tailscale connections
                 ufw --force enable",
            );
            match closed {
                Ok(out) => println!("{out}"),
                Err(e) => warn(&format!("Could not close them: {e}")),
            }
        }
    }

    progress.end_step();
    let tailscale_note = if serving == Serving::Tailscale {
        ", with Tailscale on,"
    } else {
        ""
    };
    println!(
        "\n{}\nOn your phone{tailscale_note} open {url}, log in as {account} and add it to the home
screen.

  spares sync cloud       sync both ways and copy files (sync.interval_minutes = {interval}
                          syncs in the background, without copying files)
  spares sync conflicts   resolve notes tagged sync-conflict
  spares deploy update    update the server",
        "Next".bold()
    );
    progress.finish();
    Ok(())
}

const NOTE_COUNTS: &str = "SELECT (SELECT COUNT(*) FROM note) || ' notes, ' || \
                           (SELECT COUNT(*) FROM card) || ' cards, ' || \
                           (SELECT COUNT(*) FROM review_log) || ' reviews';";

/// The file of a `sqlite:` database URL.
fn database_path(database_url: &str) -> Result<PathBuf, Error> {
    let path = database_url
        .strip_prefix("sqlite://")
        .or_else(|| database_url.strip_prefix("sqlite:"))
        .ok_or_else(|| miette!("Not a SQLite database: {database_url}"))?;
    Ok(PathBuf::from(path.split('?').next().unwrap_or(path)))
}

/// Sets `remote_host` and `interval_minutes` (asked) in the [sync] table of config.toml. Returns
/// the interval.
fn set_up_config(user: &str, host: &str) -> Result<u64, Error> {
    let config = read_external_config().map_err(|e| miette!("{e}"))?;
    // 0, the default, means never, so it is only kept once syncing was set up
    let default = if config.sync.url.is_some() {
        config.sync.interval_minutes
    } else {
        15
    };
    let interval = without_footer(|| {
        CustomType::<u64>::new("Sync in the background every how many minutes (0 for never)?")
            .with_default(default)
            .with_error_message("Type a whole number.")
            .prompt()
    })
    .map_err(|e| miette!("{e}"))?;
    let file = get_external_config_file();
    let old = fs::read_to_string(&file).unwrap_or_default();
    let new = set_sync_values(
        &old,
        [
            ("remote_host", format!("{user}@{host}").into()),
            #[allow(clippy::cast_possible_wrap)]
            ("interval_minutes", (interval as i64).into()),
        ],
    )
    .map_err(|e| miette!("{e}"))?;
    if new != old {
        let had_file = file.exists();
        if had_file {
            let backup = file.with_extension("toml.bak");
            write_owner_only(&backup, &old)?;
        }
        write_owner_only(&file, &new)?;
        println!(
            "Set remote_host and interval_minutes in the [sync] table of {}.",
            file.display()
        );
        if had_file {
            println!("The old one is config.toml.bak.");
        }
    }
    Ok(interval)
}

/// Writes `contents` to `path` via a mode-0600 temporary file so `config.toml` (which may hold a
/// `[sync]` bearer token) is never readable by other local users.
fn write_owner_only(path: &std::path::Path, contents: &str) -> Result<(), Error> {
    let tmp = path.with_extension("toml.tmp");
    let _ = fs::remove_file(&tmp);
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut out = options.open(&tmp).into_diagnostic()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            out.set_permissions(fs::Permissions::from_mode(0o600))
                .into_diagnostic()?;
        }
        std::io::Write::write_all(&mut out, contents.as_bytes()).into_diagnostic()?;
    }
    fs::rename(&tmp, path).into_diagnostic()
}

/// Waits until this machine's host answers, which `spares host init` set up.
async fn wait_for_local_host(base_url: &str, client: &reqwest::Client) -> Result<(), Error> {
    loop {
        match client.get(format!("{base_url}/api/me")).send().await {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(response) if response.status() == StatusCode::UNAUTHORIZED => {
                warn(&format!(
                    "The host at {base_url} doesn't know this machine's CLI. Run `spares login`."
                ));
            }
            _ => warn(&format!(
                "No spares host answers at {base_url}. Start it (`spares_server`)."
            )),
        }
        pause("Press Enter once it is running. ")?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_path_drops_the_scheme_and_options() {
        assert_eq!(
            database_path("sqlite:///Users/me/spares-main.sqlite").unwrap(),
            PathBuf::from("/Users/me/spares-main.sqlite")
        );
        assert_eq!(
            database_path("sqlite:/tmp/db.sqlite?mode=rwc").unwrap(),
            PathBuf::from("/tmp/db.sqlite")
        );
        assert!(database_path("postgres://x").is_err());
    }

    #[test]
    fn a_server_without_a_user_is_logged_in_to_as_root() {
        assert_eq!(
            login_of("spares"),
            ("root@spares".to_string(), "spares".to_string(), true)
        );
        assert_eq!(
            login_of("root@10.0.0.2"),
            ("root@10.0.0.2".to_string(), "10.0.0.2".to_string(), true)
        );
        assert_eq!(
            login_of("me@home.example.ts.net"),
            (
                "me@home.example.ts.net".to_string(),
                "home.example.ts.net".to_string(),
                false
            )
        );
    }

    #[test]
    fn serving_picks_what_setup_vps_sets_up() {
        assert_eq!(Serving::of(None, None).setup_args(), ["--tailscale"]);
        assert_eq!(
            Serving::of(Some("s.example.com".into()), None).setup_args(),
            ["--domain", "s.example.com"]
        );
        assert_eq!(
            Serving::of(None, Some("https://s.example.com/".into())).setup_args(),
            ["--public-url", "https://s.example.com"]
        );
    }
}
