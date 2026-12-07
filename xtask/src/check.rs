//! `cargo xtask check [--browsers "chromium webkit firefox"] [--no-e2e]`: spares' checks, run in
//! this checkout. They are what GitHub Actions used to run on every push:
//!
//! 1. Rust: `cargo test` and `cargo clippy` over the workspace (without `spares_wasm`), then
//!    `spares_core`'s own tests and the server and CLI without the `language-tools` feature,
//!    which the workspace's tests turn on.
//! 2. `spares_wasm`, checked for `wasm32-unknown-unknown`.
//! 3. The web app's unit tests, eslint, its formatting (oxfmt) and `tsc -b`.
//! 4. The end-to-end tests, unless `--no-e2e`: `bun run build`, pandoc.wasm's Markdown rendering
//!    against the server's (`pandocWasm.test.ts`; the build ships Weavon's module, whose test is
//!    among the unit tests, so pandoc.wasm is downloaded for it), then `bun run e2e`,
//!    `e2e/language_tools.ts` and `e2e/anki_import.ts` in each browser of `--browsers` (Chromium
//!    by default; `SPARES_CI_BROWSERS` sets it too).
//!
//! It stops at the first failure. To check a commit rather than the working copy, and for the push
//! gate, use `cargo xtask check-rev`, which runs this in a workspace of its own
//! (`scripts/ci/check_rev.sh`). Needs bun, a clang that targets wasm (see [`crate::wasm_c_env`]),
//! the Typst CLI at the version in `Cargo.lock` (the render tests compare against it), and
//! pandoc and LaTeX for the end-to-end tests. On Linux, also bubblewrap, which renders run in.

use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;

/// What `cargo xtask check` was asked to do
struct Options {
    /// Browsers the end-to-end tests run in
    browsers: Vec<String>,
    /// Whether to run the end-to-end tests
    e2e: bool,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut browsers = env::var("SPARES_CI_BROWSERS").unwrap_or_else(|_| "chromium".into());
        let mut e2e = true;
        let mut args = args;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--browsers" => {
                    browsers = args.next().context("--browsers needs a list of browsers")?;
                }
                "--no-e2e" => e2e = false,
                _ => bail!(
                    "Usage: cargo xtask check [--browsers \"chromium webkit firefox\"] [--no-e2e]"
                ),
            }
        }
        let browsers: Vec<String> = browsers.split_whitespace().map(str::to_owned).collect();
        for browser in &browsers {
            if !["chromium", "webkit", "firefox"].contains(&browser.as_str()) {
                bail!("Unknown browser {browser}: chromium, webkit or firefox");
            }
        }
        Ok(Self { browsers, e2e })
    }
}

/// A command to run in `dir`, with the environment every check shares
struct Runner<'a> {
    root: &'a Path,
    /// Variables for every command: the C compiler for wasm, and cheap test builds
    env: Vec<(String, std::ffi::OsString)>,
}

impl Runner<'_> {
    /// Prints `step`, then runs `program args` in `dir` (relative to the repository), failing
    /// if it does
    fn run(&self, step: &str, dir: &str, program: &str, args: &[&str]) -> Result<()> {
        println!("\n==> {step}");
        let status = Command::new(program)
            .current_dir(self.root.join(dir))
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .status()
            .with_context(|| format!("Running {program} failed (is it installed?)"))?;
        if !status.success() {
            bail!("{step} failed: `{program} {}`", args.join(" "));
        }
        Ok(())
    }

    /// [`Runner::run`] with cargo, at the repository's root
    fn cargo(&self, step: &str, args: &[&str]) -> Result<()> {
        let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        self.run(step, ".", &cargo, args)
    }
}

pub fn run(args: impl Iterator<Item = String>) -> Result<()> {
    let options = Options::parse(args)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    check_typst_version(root)?;

    let mut env: Vec<(String, std::ffi::OsString)> = vec![
        ("CARGO_PROFILE_TEST_DEBUG".into(), "0".into()),
        ("CARGO_PROFILE_DEV_DEBUG".into(), "0".into()),
    ];
    for (name, value) in crate::wasm_c_env()? {
        env.push((name.into(), value));
    }
    let runner = Runner { root, env };

    rust_checks(&runner)?;
    web_checks(&runner)?;
    if !options.e2e {
        println!("\n==> Passed (end-to-end tests skipped)");
        return Ok(());
    }
    e2e_checks(runner, &options.browsers)?;
    println!("\n==> Passed");
    Ok(())
}

const FRONTEND: &str = "spares_frontend/frontend";

/// The Rust workspace's tests and clippy, and the builds the workspace's own tests don't cover
fn rust_checks(runner: &Runner) -> Result<()> {
    runner.cargo(
        "cargo test",
        &[
            "test",
            "--locked",
            "--workspace",
            "--exclude",
            "spares_wasm",
        ],
    )?;
    runner.cargo(
        "cargo clippy",
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--exclude",
            "spares_wasm",
            "--all-targets",
        ],
    )?;
    runner.cargo(
        "Without the language-tools feature: spares_core's tests",
        &["test", "--locked", "-p", "spares_core", "--lib"],
    )?;
    runner.cargo(
        "Without the language-tools feature: the server and CLI",
        &[
            "check",
            "--locked",
            "-p",
            "spares_server",
            "-p",
            "spares_cli",
            "--no-default-features",
            "--all-targets",
        ],
    )?;
    runner.cargo(
        "spares_wasm for wasm32-unknown-unknown",
        &[
            "check",
            "--locked",
            "-p",
            "spares_wasm",
            "--target",
            "wasm32-unknown-unknown",
        ],
    )?;
    Ok(())
}

/// The web app's dependencies, unit tests, lint, formatting and types
fn web_checks(runner: &Runner) -> Result<()> {
    runner.run(
        "Web app: install",
        FRONTEND,
        "bun",
        &["install", "--frozen-lockfile"],
    )?;
    runner.run("Web app: unit tests", FRONTEND, "bun", &["run", "test"])?;
    runner.run("Web app: lint", FRONTEND, "bun", &["run", "lint"])?;
    runner.run(
        "Web app: formatting",
        FRONTEND,
        "bun",
        &["run", "fmt:check"],
    )?;
    runner.run("Web app: tsc", FRONTEND, "npx", &["tsc", "-b"])?;
    Ok(())
}

/// The end-to-end tests, in each of `browsers`
fn e2e_checks(mut runner: Runner, browsers: &[String]) -> Result<()> {
    // pandoc-wasm.ts asks GitHub's API for pandoc.wasm's release, which allows few requests without
    // a token
    if env::var_os("GITHUB_TOKEN").is_none()
        && let Ok(output) = Command::new("gh").args(["auth", "token"]).output()
        && output.status.success()
    {
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !token.is_empty() {
            runner.env.push(("GITHUB_TOKEN".into(), token.into()));
        }
    }
    runner.cargo(
        "cargo build (the server the end-to-end tests start)",
        &[
            "build",
            "--locked",
            "-p",
            "spares_server",
            "-p",
            "spares_cli",
        ],
    )?;
    runner.run("bun run build", FRONTEND, "bun", &["run", "build"])?;
    // Builds ship Weavon's module unless `SPARES_MARKDOWN_CONVERTER=pandoc`, so pandoc.wasm, which
    // such a build would ship, is downloaded here for its test
    runner.run(
        "pandoc.wasm, for builds that ship it",
        FRONTEND,
        "bun",
        &[
            "-e",
            "await (await import('./pandoc-wasm.ts')).pandocWasm()",
        ],
    )?;
    runner.run(
        "Browser (pandoc.wasm) and server Markdown rendering",
        FRONTEND,
        "bun",
        &["test", "./src/local/pandocWasm.test.ts"],
    )?;
    for browser in browsers {
        let package = if browser == "chromium" {
            "chromium-headless-shell"
        } else {
            browser
        };
        runner.run(
            &format!("Playwright's {browser}"),
            FRONTEND,
            "bunx",
            &["playwright-core", "install", package],
        )?;
        runner.run(
            &format!("e2e in {browser}"),
            FRONTEND,
            "bun",
            &["run", "e2e", browser],
        )?;
        runner.run(
            &format!("Dictionary lookup on markdown-language-tools cards in {browser}"),
            FRONTEND,
            "bun",
            &["e2e/language_tools.ts", browser],
        )?;
        runner.run(
            &format!("Importing an Anki package in {browser}"),
            FRONTEND,
            "bun",
            &["e2e/anki_import.ts", browser],
        )?;
    }
    Ok(())
}

/// Fails unless the `typst` on PATH is the version spares links, which the render tests compare
/// against
fn check_typst_version(root: &Path) -> Result<()> {
    let want = locked_version(&root.join("Cargo.lock"), "typst")?;
    let have = Command::new("typst")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| {
            String::from_utf8_lossy(&output.stdout)
                .split_whitespace()
                .nth(1)
                .map(str::to_owned)
        });
    if have.as_deref() != Some(want.as_str()) {
        bail!(
            "The render tests need the Typst CLI {want} on PATH (found {})",
            have.as_deref().unwrap_or("none")
        );
    }
    Ok(())
}

/// The version of the package `name` in the lock file `path`
fn locked_version(path: &PathBuf, name: &str) -> Result<String> {
    let lock =
        std::fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == format!("name = \"{name}\"")
            && let Some(version) = lines.next().and_then(|l| l.strip_prefix("version = \""))
        {
            return Ok(version.trim_end_matches('"').to_owned());
        }
    }
    bail!("{name} isn't in {}", path.display())
}
