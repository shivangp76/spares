//! Running the programs `spares deploy` drives, over SSH or here, and asking the user.

use std::ffi::OsStr;
use std::io::BufRead as _;
use std::io::BufReader;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use colored::Colorize;
use inquire::Confirm;
use miette::Error;
use miette::IntoDiagnostic;
use miette::miette;

use super::progress::without_footer;

pub(super) fn warn(message: &str) {
    eprintln!("{}", message.yellow());
}

/// Asks a yes or no question, yes by default. Escape answers no.
pub(super) fn confirm(question: &str) -> Result<bool, Error> {
    match without_footer(|| Confirm::new(question).with_default(true).prompt()) {
        Ok(answer) => Ok(answer),
        Err(inquire::InquireError::OperationCanceled) => Ok(false),
        Err(e) => Err(miette!("{e}")),
    }
}

/// Waits for Enter.
pub(super) fn pause(message: &str) -> Result<(), Error> {
    without_footer(|| {
        print!("{message}");
        std::io::stdout().flush().into_diagnostic()?;
        std::io::stdin()
            .read_line(&mut String::new())
            .into_diagnostic()?;
        Ok(())
    })
}

pub(super) fn command_exists(name: &str) -> bool {
    crate::utils::command_exists(name)
}

/// `s` quoted for a POSIX shell.
pub(super) fn quote(s: &str) -> String {
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c));
    if plain {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Runs `command`, failing if it does.
pub(super) fn run(command: &mut Command) -> Result<(), Error> {
    let status = command
        .status()
        .map_err(|e| miette!("Could not run {}: {e}", program(command)))?;
    if status.success() {
        Ok(())
    } else {
        Err(miette!("{} failed ({status}).", program(command)))
    }
}

/// Runs `command` without showing its output unless it fails, e.g. alongside another command
/// that shows its own.
pub(super) fn run_quietly(command: &mut Command) -> Result<(), Error> {
    let output = command
        .output()
        .map_err(|e| miette!("Could not run {}: {e}", program(command)))?;
    if output.status.success() {
        return Ok(());
    }
    let mut stderr = std::io::stderr().lock();
    let _ = stderr.write_all(&output.stdout);
    let _ = stderr.write_all(&output.stderr);
    Err(miette!("{} failed ({}).", program(command), output.status))
}

/// The output of `command`, trimmed, failing if it does. Its errors go to the terminal.
pub(super) fn output(command: &mut Command) -> Result<String, Error> {
    let output = command
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| miette!("Could not run {}: {e}", program(command)))?;
    if !output.status.success() {
        return Err(miette!("{} failed ({}).", program(command), output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn program(command: &Command) -> String {
    let program = command.get_program().to_string_lossy();
    match command.get_args().next().and_then(OsStr::to_str) {
        Some(arg) if !arg.starts_with('-') && program != "ssh" => format!("`{program} {arg}`"),
        _ => format!("`{program}`"),
    }
}

/// ssh and scp sharing one connection per host for the whole run, so Tailscale SSH asks to log in
/// at most once.
pub(super) struct Ssh {
    options: Vec<String>,
}

impl Ssh {
    pub(super) fn new() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        if !home.is_empty() {
            let _ = std::fs::create_dir_all(Path::new(&home).join(".ssh"));
        }
        Self {
            options: [
                "-o",
                "ControlMaster=auto",
                "-o",
                &format!("ControlPath={home}/.ssh/spares-deploy-%C"),
                "-o",
                "ControlPersist=10m",
            ]
            .map(String::from)
            .to_vec(),
        }
    }

    /// `ssh` with the shared connection's options; add the host and the command.
    pub(super) fn command(&self) -> Command {
        let mut command = Command::new("ssh");
        command.args(&self.options);
        command
    }

    /// Opens the shared connection to `host`, failing within seconds if it can't, and at once if
    /// Tailscale SSH first wants you to sign in again in a browser (its "check" mode), with the
    /// link, instead of waiting on the sign-in in the middle of a run.
    pub(super) fn connect(&self, host: &str) -> Result<(), Error> {
        const TIMEOUT: Duration = Duration::from_secs(30);
        if host.starts_with('-') {
            return Err(miette!("Invalid SSH host: {host}"));
        }
        let mut child = self
            .command()
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=20",
                "--",
                host,
                "true",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| miette!("Could not run `ssh`: {e}"))?;
        let stderr = child.stderr.take().expect("stderr is piped");
        // Read apart, since a connection left open for later commands can keep the pipe open
        // after this ssh exits
        let (lines, received) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if lines.send(line).is_err() {
                    break;
                }
            }
        });
        let deadline = Instant::now() + TIMEOUT;
        let mut said = Vec::new();
        loop {
            let status = child.try_wait().into_diagnostic()?;
            said.extend(received.try_iter());
            if let Some(url) = tailscale_check_url(&said) {
                let _ = child.kill();
                let _ = child.wait();
                // Apart from the error, which wraps lines and could break the link
                eprintln!(
                    "Tailscale SSH wants you to sign in again before reaching {host}:\n{url}"
                );
                return Err(miette!(
                    "Open the link above to sign in to Tailscale, then run this again."
                ));
            }
            if let Some(status) = status {
                if status.success() {
                    return Ok(());
                }
                return Err(miette!(
                    "Could not reach {host} over SSH ({status}).\n{}",
                    said.join("\n")
                ));
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(miette!(
                    "{host} did not answer over SSH in {} seconds.\n{}",
                    TIMEOUT.as_secs(),
                    said.join("\n")
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The output of `remote_command`, a shell command, run on `host`.
    pub(super) fn output(&self, host: &str, remote_command: &str) -> Result<String, Error> {
        if host.starts_with('-') {
            return Err(miette::miette!("Invalid SSH host: {host}"));
        }
        output(self.command().args(["--", host, remote_command]))
    }

    /// Makes the directory `destination` (`host:path`, the path relative to the home directory)
    /// a copy of the directory `source` with rsync, which sends only what differs. Returns how
    /// many bytes it sent.
    pub(super) fn sync(&self, source: &Path, destination: &str) -> Result<u64, Error> {
        let mut source = source.as_os_str().to_owned();
        // Its contents, not the directory itself
        source.push("/");
        let ssh_cmd = format!(
            "ssh {}",
            self.options
                .iter()
                .map(|o| quote(o))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let stats = output(
            Command::new("rsync")
                .args(["-rlptz", "--checksum", "--delete", "--stats", "-e"])
                .arg(ssh_cmd)
                .arg("--rsync-path=mkdir -p .cache && rsync")
                .arg(source)
                .arg(destination),
        )?;
        Ok(bytes_sent(&stats))
    }
}

/// The link in Tailscale SSH's banner asking to sign in again ("# Tailscale SSH requires an
/// additional check. # To authenticate, visit: <link>"), once ssh has printed it.
fn tailscale_check_url(lines: &[String]) -> Option<&str> {
    if !lines
        .iter()
        .any(|line| line.contains("Tailscale SSH requires an additional check"))
    {
        return None;
    }
    lines
        .iter()
        .flat_map(|line| line.split_whitespace())
        .find(|word| word.starts_with("https://"))
}

/// The bytes sent, from rsync's `--stats`: "Total sent: 1234 B" from macOS's openrsync, or "Total
/// bytes sent: 1,234" from rsync 3. 0 if neither is there.
fn bytes_sent(stats: &str) -> u64 {
    stats
        .lines()
        .find_map(|line| {
            line.strip_prefix("Total sent:")
                .or_else(|| line.strip_prefix("Total bytes sent:"))
        })
        .and_then(|rest| {
            rest.chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .ok()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_leaves_plain_words_alone() {
        assert_eq!(
            quote("/Users/me/.local/share/spares"),
            "/Users/me/.local/share/spares"
        );
        assert_eq!(quote("America/New_York"), "America/New_York");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("$HOME"), "'$HOME'");
    }

    #[test]
    fn tailscale_check_url_from_its_banner() {
        let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();
        let banner = lines(
            "# Tailscale SSH requires an additional check.\n# To authenticate, visit: \
             \n#\n#     https://login.tailscale.com/a/abc123\n#",
        );
        assert_eq!(
            tailscale_check_url(&banner),
            Some("https://login.tailscale.com/a/abc123")
        );
        let same_line = lines(
            "# Tailscale SSH requires an additional check.\n# To authenticate, visit: \
             https://login.tailscale.com/a/abc123",
        );
        assert_eq!(
            tailscale_check_url(&same_line),
            Some("https://login.tailscale.com/a/abc123")
        );
        // The link has not come yet
        assert_eq!(
            tailscale_check_url(&lines("# Tailscale SSH requires an additional check.")),
            None
        );
        assert_eq!(
            tailscale_check_url(&lines("ssh: connect to host x: https://example.com")),
            None
        );
    }

    #[test]
    fn bytes_sent_from_either_rsync() {
        assert_eq!(
            bytes_sent("Matched data: 0 B\nTotal sent: 88500 B\nTotal received: 26 B"),
            88500
        );
        assert_eq!(
            bytes_sent("Total bytes sent: 1,234,567\nTotal bytes received: 35"),
            1_234_567
        );
        assert_eq!(bytes_sent(""), 0);
    }
}
