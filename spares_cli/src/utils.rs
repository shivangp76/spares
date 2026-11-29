use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use miette::Error;
use miette::miette;
use reqwest::Client;
use reqwest::StatusCode;
use serde_json::Map;
use serde_json::Value;
use spares_core::model::NoteId;
use spares_core::parsers::Parseable;
use spares_core::parsers::ParserVariantConfig;
use spares_core::parsers::RenderOutputDirectoryType;
use spares_core::parsers::find_parser;
use spares_core::parsers::find_parser_cached;
use spares_core::parsers::generate_files::CardSide;
use spares_core::parsers::generate_files::RenderOutputType;
use spares_core::parsers::get_all_parsers;
use spares_core::parsers::get_output_raw_dir;
use spares_core::parsers::resolve_parser_with_variants;
use spares_core::schema::parser::ParserResponse;
use spares_core::schema::undo::EventSummary;
use spares_core::schema::undo::RedoEventRequest;
use spares_core::schema::undo::RedoEventResponse;
use spares_core::schema::undo::UndoEventRequest;
use spares_core::schema::undo::UndoEventResponse;

pub(crate) fn page_limit_queries(
    page: Option<usize>,
    limit: Option<usize>,
) -> Vec<(&'static str, String)> {
    let mut queries = Vec::new();
    if let Some(page) = page {
        queries.push(("page", page.to_string()));
    }
    if let Some(limit) = limit {
        queries.push(("limit", limit.to_string()));
    }
    queries
}

pub(crate) fn parse_list(data: &str) -> Vec<String> {
    data.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
}

pub(crate) fn parse_custom_data(s: &str) -> Result<Map<String, Value>, Error> {
    let v: Value = serde_json::from_str::<Value>(s)
        .map_err(|e| miette!("invalid --custom-data JSON: {}", e))?;
    match v {
        Value::Object(m) => Ok(m),
        other => Err(miette!(
            "invalid --custom-data JSON: expected a JSON object, got {}",
            match other {
                Value::Array(_) => "array",
                Value::String(_) => "string",
                Value::Number(_) => "number",
                Value::Bool(_) => "bool",
                Value::Null => "null",
                Value::Object(_) => unreachable!(),
            }
        )),
    }
}

/// Compares the server's `X-Spares-Version` header against this CLI's version and returns a
/// warning message if their major or minor versions differ (or pre-release versions under 0.x
/// differ). Patch differences within the same `major.minor` are considered compatible.
fn version_mismatch_warning(server_version: &str, cli_version: &str) -> Option<String> {
    let parse_major_minor = |v: &str| -> Option<(u64, u64)> {
        let core = v.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        Some((major, minor))
    };
    let s = parse_major_minor(server_version);
    let c = parse_major_minor(cli_version);
    let incompatible = match (s, c) {
        (Some((0, _)), Some((0, _))) => server_version != cli_version,
        (Some((sm, sn)), Some((cm, cn))) => sm != cm || sn != cn,
        _ => server_version != cli_version,
    };
    if !incompatible {
        return None;
    }
    let hint = match (s, c) {
        (Some(s), Some(c)) if s > c => "consider updating the spares CLI",
        (Some(s), Some(c)) if s < c => "consider updating spares_server",
        _ => "consider updating spares so both sides match",
    };
    Some(format!(
        "Warning: server is spares {server_version}, CLI is {cli_version} ({hint})."
    ))
}

/// Warns once per CLI invocation if the server's `X-Spares-Version` header does not match this
/// CLI's major.minor version.
pub(crate) fn check_server_version(response: &reqwest::Response) {
    static WARNED: AtomicBool = AtomicBool::new(false);
    let Some(server_version) = response
        .headers()
        .get(spares_server::route::VERSION_HEADER)
        .and_then(|v| v.to_str().ok())
    else {
        return;
    };
    if let Some(warning) = version_mismatch_warning(server_version, env!("CARGO_PKG_VERSION"))
        && !WARNED.swap(true, Ordering::Relaxed)
    {
        eprintln!("{warning}");
    }
}

async fn response_error_message(response: reqwest::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if let Ok(json) = serde_json::from_str::<Value>(&body) {
        if let Some(Value::String(message)) = json.get("message") {
            return message.clone();
        }
        if let Some(message) = json.get("message") {
            return message.to_string();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        status.to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) async fn ensure_ok(response: reqwest::Response) -> Result<reqwest::Response, Error> {
    check_server_version(&response);
    let status = response.status();
    if status != StatusCode::OK {
        let message = response_error_message(response).await;
        return Err(miette!("{message}"));
    }
    Ok(response)
}

pub(crate) async fn undo_event(
    base_url: &str,
    client: &Client,
    request: UndoEventRequest,
) -> Result<Option<UndoEventResponse>, String> {
    let url = format!("{}/api/undo", base_url);
    let response = client
        .post(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    check_server_version(&response);
    if response.status() != StatusCode::OK {
        let message = response_error_message(response).await;
        return Err(format!("Failed to undo event: {message}"));
    }
    let undo_response: Option<UndoEventResponse> =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(undo_response)
}

/// Prints what an undo or redo reversed, e.g. `Undone: Rate card 3 (Good) [event 12]`.
pub(crate) fn print_reverted(verb: &str, events: &[EventSummary]) {
    if let [event] = events {
        println!("{verb}: {} [event {}]", event.description, event.id);
        return;
    }
    println!("{verb} {} events:", events.len());
    for event in events {
        println!("  - {} [event {}]", event.description, event.id);
    }
}

pub(crate) async fn redo_event(
    base_url: &str,
    client: &Client,
    request: RedoEventRequest,
) -> Result<Option<RedoEventResponse>, String> {
    let url = format!("{}/api/redo", base_url);
    let response = client
        .post(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    check_server_version(&response);
    if response.status() != StatusCode::OK {
        let message = response_error_message(response).await;
        return Err(format!("Failed to redo event: {message}"));
    }
    let redo_response: Option<RedoEventResponse> =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(redo_response)
}

fn cli_parser_variants() -> &'static RwLock<HashMap<String, String>> {
    static VARIANTS: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    VARIANTS.get_or_init(|| RwLock::new(HashMap::new()))
}

pub(crate) fn find_cli_parser(name: &str) -> Result<Box<dyn Parseable>, spares_core::Error> {
    let all = get_all_parsers();
    if let Ok(parser) = find_parser_cached(name, &all) {
        return Ok(parser);
    }
    let map = cli_parser_variants()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    resolve_parser_with_variants(name, &map, &all)
}

/// Fetches custom parser variants from the server if `name` is not a built-in parser and isn't
/// cached yet, then resolves `name`.
pub(crate) async fn resolve_cli_parser(
    client: &Client,
    base_url: &str,
    name: &str,
) -> Result<Box<dyn Parseable>, Error> {
    if let Ok(parser) = find_cli_parser(name) {
        return Ok(parser);
    }
    load_cli_parser_variants(client, base_url).await;
    find_cli_parser(name).map_err(|e| miette!("{e}"))
}

/// Lazily loads custom parser variants from `/api/parsers` into the process cache (used before
/// formatting paths/JSON when any item uses a non-built-in parser name).
pub(crate) async fn ensure_cli_parser_variants_for<'a>(
    client: &Client,
    base_url: &str,
    names: impl IntoIterator<Item = &'a str>,
) {
    let all = get_all_parsers();
    let needs_fetch = names
        .into_iter()
        .any(|name| find_parser(name, &all).is_err() && find_cli_parser(name).is_err());
    if needs_fetch {
        load_cli_parser_variants(client, base_url).await;
    }
}

async fn load_cli_parser_variants(client: &Client, base_url: &str) {
    let url = format!("{base_url}/api/parsers");
    let Ok(response) = client.get(url).query(&[("limit", "1000")]).send().await else {
        return;
    };
    if !response.status().is_success() {
        return;
    }
    let Ok(parsers) = response.json::<Vec<ParserResponse>>().await else {
        return;
    };
    let mut map = cli_parser_variants()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for p in parsers {
        if let Ok(cfg) = serde_json::from_value::<ParserVariantConfig>(p.config)
            && let Some(base) = cfg.base
        {
            map.insert(p.name, base);
        }
    }
}

pub(crate) fn compute_note_raw_path(parser_name: &str, note_id: NoteId) -> Result<PathBuf, String> {
    let parser = find_cli_parser(parser_name).map_err(|e| format!("{}", e))?;
    let mut path = get_output_raw_dir(parser.get_parser_name(), RenderOutputType::Note, None);
    path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
    path.set_extension(parser.file_extension());
    Ok(path)
}

pub(crate) fn compute_note_rendered_path(
    parser_name: &str,
    note_id: NoteId,
) -> Result<PathBuf, String> {
    let parser = find_cli_parser(parser_name).map_err(|e| format!("{}", e))?;
    let filename = parser.get_output_filename(RenderOutputType::Note, note_id);
    if spares_core::collection::current().is_none() {
        return Ok(PathBuf::from(filename));
    }
    let mut path = parser.get_output_rendered_dir(RenderOutputDirectoryType::Note);
    path.push(filename);
    Ok(path)
}

pub(crate) fn compute_card_rendered_back_path(
    parser_name: &str,
    note_id: NoteId,
    card_order: u32,
) -> Result<PathBuf, String> {
    let parser = find_cli_parser(parser_name).map_err(|e| format!("{}", e))?;
    let card_filename = parser.get_output_filename(
        RenderOutputType::Card(card_order as usize, CardSide::Back),
        note_id,
    );
    if spares_core::collection::current().is_none() {
        return Ok(PathBuf::from(card_filename));
    }
    let mut path = parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
    path.push(card_filename);
    if path.exists() {
        return Ok(path);
    }
    let mut note_path = parser.get_output_rendered_dir(RenderOutputDirectoryType::Note);
    note_path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
    Ok(note_path)
}

pub(crate) fn open_file(path: &Path) {
    if let Err(e) = open::that_detached(path) {
        println!("Failed to open file: {}", e);
    }
}

/// Whether an executable named `name` is on `PATH`.
pub(crate) fn command_exists(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| is_executable_file(&dir.join(name)))
    })
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

/// This machine's short host name (e.g. `laptop`), or `None` if it cannot be told.
pub(crate) fn machine_hostname() -> Option<String> {
    if let Ok(output) = std::process::Command::new("hostname").arg("-s").output()
        && output.status.success()
        && let Some(name) = parse_short_hostname(&String::from_utf8_lossy(&output.stdout))
    {
        return Some(name);
    }
    #[cfg(target_os = "linux")]
    for path in ["/etc/hostname", "/proc/sys/kernel/hostname"] {
        if let Ok(contents) = std::fs::read_to_string(path)
            && let Some(name) = parse_short_hostname(&contents)
        {
            return Some(name);
        }
    }
    None
}

fn parse_short_hostname(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let short = trimmed.split('.').next().unwrap_or(trimmed).trim();
    (!short.is_empty()).then(|| short.to_string())
}

/// This machine's time zone, e.g. `America/New_York`. `spares deploy` sets the server to it so
/// that both count days the same, and statistics ask the server for days in it. `None` if it
/// cannot be told.
pub(crate) fn local_timezone() -> Option<String> {
    if let Ok(zone) = std::fs::read_link("/etc/localtime")
        && let Some(name) = timezone_from_localtime_target(&zone)
    {
        return Some(name);
    }
    if let Ok(contents) = std::fs::read_to_string("/etc/timezone")
        && let Some(name) = parse_timezone_name(&contents)
    {
        return Some(name);
    }
    if let Ok(tz) = std::env::var("TZ")
        && let Some(name) = parse_timezone_name(&tz)
    {
        return Some(name);
    }
    #[cfg(target_os = "linux")]
    if let Ok(output) = std::process::Command::new("timedatectl")
        .args(["show", "-p", "Timezone", "--value"])
        .output()
        && output.status.success()
        && let Some(name) = parse_timezone_name(&String::from_utf8_lossy(&output.stdout))
    {
        return Some(name);
    }
    None
}

fn timezone_from_localtime_target(target: &Path) -> Option<String> {
    let zone = target.to_str()?;
    let (_, name) = zone.split_once("/zoneinfo/")?;
    parse_timezone_name(name)
}

fn parse_timezone_name(raw: &str) -> Option<String> {
    let name = raw.trim().trim_start_matches(':');
    if name.is_empty()
        || name.contains("..")
        || name.starts_with('/')
        || name.ends_with('/')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+'))
    {
        return None;
    }
    // Accept IANA names (`Area/Location`) and `UTC`; skip bare POSIX offset strings like `EST5EDT`.
    if name == "UTC" || name.contains('/') {
        Some(name.to_string())
    } else {
        None
    }
}

/// Asks a yes or no question before a command changes data, no by default. `Ok(false)` when the
/// user answers no or presses Escape or Ctrl-C, after printing "Cancelled.". When it can't ask, e.g.
/// without a terminal (scripts, agents, `ssh host cmd`), it fails with `skip_hint` (such as "pass
/// --yes to go ahead") rather than doing nothing with exit status 0, which looks like success.
pub(crate) fn confirm_or_fail(prompt: &str, skip_hint: &str) -> Result<bool, Error> {
    if !std::io::stdin().is_terminal() {
        return Err(miette!(
            "can't ask for confirmation without a terminal; {skip_hint}"
        ));
    }
    let answer = inquire::Confirm::new(prompt).with_default(false).prompt();
    let confirmed = confirm_answer(answer, skip_hint)?;
    if !confirmed {
        println!("Cancelled.");
    }
    Ok(confirmed)
}

/// What [`confirm_or_fail`] makes of the prompt's answer.
fn confirm_answer(
    answer: Result<bool, inquire::InquireError>,
    skip_hint: &str,
) -> Result<bool, Error> {
    use inquire::InquireError;
    match answer {
        Ok(answer) => Ok(answer),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(false),
        Err(InquireError::NotTTY) => Err(miette!(
            "can't ask for confirmation without a terminal; {skip_hint}"
        )),
        Err(e) => Err(miette!("can't ask for confirmation ({e}); {skip_hint}")),
    }
}

/// Awaits `work` while a spinner on stderr says what is being waited on and for how long, so a
/// request the server takes a while to answer, e.g. rendering every note, does not look like a
/// hang. The spinner is cleared when `work` is done and is not shown when stderr is not a
/// terminal.
pub(crate) async fn with_spinner<T>(message: &'static str, work: impl Future<Output = T>) -> T {
    let spinner = indicatif::ProgressBar::new_spinner().with_message(message);
    spinner.set_style(
        indicatif::ProgressStyle::with_template("{spinner:.cyan} {msg} ({elapsed})")
            .expect("the template is valid"),
    );
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));
    let output = work.await;
    spinner.finish_and_clear();
    output
}

#[cfg(test)]
mod tests {
    use inquire::InquireError;

    use super::*;

    #[test]
    fn a_confirmation_that_cannot_ask_fails() {
        let hint = "pass --yes to go ahead";
        assert!(confirm_answer(Ok(true), hint).unwrap());
        assert!(!confirm_answer(Ok(false), hint).unwrap());
        assert!(!confirm_answer(Err(InquireError::OperationCanceled), hint).unwrap());
        assert!(!confirm_answer(Err(InquireError::OperationInterrupted), hint).unwrap());
        let error = confirm_answer(Err(InquireError::NotTTY), hint).unwrap_err();
        assert_eq!(
            error.to_string(),
            "can't ask for confirmation without a terminal; pass --yes to go ahead"
        );
        let error = confirm_answer(Err(InquireError::IO(std::io::Error::other("closed"))), hint)
            .unwrap_err();
        assert!(error.to_string().contains("pass --yes"), "{error}");
    }

    #[test]
    fn timezone_and_hostname_parsing() {
        assert_eq!(
            timezone_from_localtime_target(Path::new("/usr/share/zoneinfo/America/New_York")),
            Some("America/New_York".to_string())
        );
        assert_eq!(
            timezone_from_localtime_target(Path::new("../usr/share/zoneinfo/Europe/Berlin")),
            Some("Europe/Berlin".to_string())
        );
        assert_eq!(
            parse_timezone_name("America/Chicago\n"),
            Some("America/Chicago".to_string())
        );
        assert_eq!(
            parse_timezone_name(":Etc/GMT+5"),
            Some("Etc/GMT+5".to_string())
        );
        assert_eq!(parse_timezone_name("UTC"), Some("UTC".to_string()));
        assert_eq!(parse_timezone_name("XXX-1:47:30"), None);
        assert_eq!(parse_timezone_name("../etc/passwd"), None);

        assert_eq!(
            parse_short_hostname("laptop.local\n"),
            Some("laptop".to_string())
        );
        assert_eq!(parse_short_hostname("  \n"), None);
    }

    #[test]
    fn version_mismatch_warning_checks_major_and_minor() {
        assert_eq!(version_mismatch_warning("1.0.0", "1.0.0"), None);
        assert_eq!(version_mismatch_warning("1.0.2", "1.0.0"), None);
        assert_eq!(version_mismatch_warning("1.0.0", "1.0.5"), None);
        let newer_server = version_mismatch_warning("1.1.0", "1.0.0").unwrap();
        assert!(
            newer_server.contains("updating the spares CLI"),
            "{newer_server}"
        );
        let older_server = version_mismatch_warning("1.0.0", "1.2.0").unwrap();
        assert!(
            older_server.contains("updating spares_server"),
            "{older_server}"
        );
        let major_diff = version_mismatch_warning("2.0.0", "1.0.0").unwrap();
        assert!(
            major_diff.contains("updating the spares CLI"),
            "{major_diff}"
        );
        assert!(version_mismatch_warning("0.0.1-alpha.1", "0.0.1-alpha.2").is_some());
    }
}
