use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use inquire::DateSelect;
use reqwest::Client;
use reqwest::StatusCode;
use serde_json::Value;
use spares_core::api::review::new_action_id;
use spares_core::model::CardId;
use spares_core::model::NoteId;
use spares_core::schema::card::CardResponse;
use spares_core::schema::card::CardsSelector;
use spares_core::schema::card::ForgetCardResponse;
use spares_core::schema::card::SpecialStateUpdate;
use spares_core::schema::card::UpdateCardsRequest;
use spares_core::schema::card::UpdateCardsResponse;
use spares_core::schema::note::NotesSelector;
use spares_core::schema::note::SearchNotesRequest;
use spares_core::schema::note::SearchNotesResponse;
use spares_core::schema::note::UpdateNotesRequest;
use spares_core::schema::note::UpdateNotesResponse;
use spares_core::schema::note::UpdateTags;
use spares_core::schema::review::GetReviewCardResponse;
use spares_core::schema::review::Rating;
use spares_core::schema::review::RatingSubmission;
use spares_core::schema::review::StatisticsResponse;
use spares_core::schema::review::StudyAction;
use spares_core::schema::review::SubmitStudyActionRequest;
use spares_core::schema::review::SubmitStudyActionResponse;
use spares_core::search::QueryReturnItemType;
use tokio::io::AsyncBufReadExt;

use super::ReviewAction;

fn substitute_placeholders(
    open_command: &str,
    file_path: &Path,
    card_id: Option<&str>,
) -> Result<String, String> {
    if open_command.contains("{card_id}") && card_id.is_none() {
        return Err(
            "open command references {card_id} but no card id is available (e.g. a note). \
             Use SPARES_RENDERED_FILE_OPEN_COMMAND_CARD for card contexts or remove \
             {card_id} from your note command."
                .to_string(),
        );
    }
    let file_str = file_path.display().to_string();
    let escaped_file = format!("'{}'", file_str.replace('\'', "'\\''"));
    let mut cmd = open_command.replace("{pdf_file}", &escaped_file);
    if let Some(cid) = card_id {
        cmd = cmd.replace("{card_id}", cid);
    }
    Ok(cmd)
}

pub(crate) fn open_rendered_file(
    file_path: &Path,
    open_command_opt: Option<&str>,
    card_id: Option<&str>,
    _first: bool,
) -> Result<Child, String> {
    let open_command_opt = open_command_opt.filter(|x| !x.is_empty());
    if let Some(open_command) = open_command_opt {
        let has_placeholder =
            open_command.contains("{pdf_file}") || open_command.contains("{card_id}");
        if has_placeholder {
            let cmd = substitute_placeholders(open_command, file_path, card_id)?;
            return Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .stdout(Stdio::null()) // Hide output from terminal
                .stderr(Stdio::null()) // Hide output from terminal
                .spawn()
                .map_err(|e| format!("Failed to open rendered file: {}", e));
        }
        let mut parts = open_command.split_whitespace();
        let program = parts
            .next()
            .ok_or_else(|| "Unreachable by outer filter: Empty command".to_string())?;
        let args = parts.collect::<Vec<_>>();
        let mut command = Command::new(program);
        command.args(&args);
        command.arg(file_path);
        return command
            .stdout(Stdio::null()) // Hide output from terminal
            .stderr(Stdio::null()) // Hide output from terminal
            .spawn()
            .map_err(|e| format!("Failed to open rendered file: {}", e));
    }
    default_open_command(file_path)
        .stdout(Stdio::null()) // Hide output from terminal
        .stderr(Stdio::null()) // Hide output from terminal
        .spawn()
        .map_err(|e| format!("Failed to open rendered file: {}", e))
    // This won't work because we need the Child to kill it after
    // open::that(file_path).map_err(|e| format!("{}", e))
}

fn default_open_command(file_path: &Path) -> Command {
    if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg("--background").arg(file_path);
        command
    } else if cfg!(target_os = "linux") {
        let program = linux_open_program(
            std::env::var_os("WSL_DISTRO_NAME").is_some(),
            crate::utils::command_exists,
        );
        let mut command = Command::new(program);
        command.arg(file_path);
        command
    } else {
        open::commands(file_path)
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                let mut command = Command::new("xdg-open");
                command.arg(file_path);
                command
            })
    }
}

fn linux_open_program(is_wsl: bool, has_command: impl Fn(&str) -> bool) -> &'static str {
    if is_wsl && has_command("wslview") {
        "wslview"
    } else {
        "xdg-open"
    }
}

pub(crate) fn close_rendered_file(
    rendered_file_child: &mut Child,
    close_command_opt: Option<&str>,
    last: bool,
) -> Result<(), String> {
    let close_command_opt = close_command_opt.filter(|x| !x.is_empty());
    if last && let Some(close_command) = close_command_opt {
        let mut parts = close_command.split_whitespace();
        let program = parts
            .next()
            .ok_or_else(|| "Unreachable by outer filter: Empty command".to_string())?;
        let args = parts.collect::<Vec<_>>();
        let mut command = Command::new(program);
        command.args(&args);
        return command
            .stdout(Stdio::null()) // Hide output from terminal
            .stderr(Stdio::null()) // Hide output from terminal
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to close rendered file: {}", e));
    }
    if close_command_opt.is_none() {
        return rendered_file_child.kill().map_err(|e| format!("{}", e));
    }
    Ok(())
}

pub(super) async fn get_scheduler_ratings(
    scheduler_name: &str,
    base_url: &str,
    client: &Client,
) -> Result<Vec<ReviewAction>, String> {
    let url = format!("{}/api/scheduler/{}/ratings", base_url, scheduler_name);
    let scheduler_ratings: Vec<Rating> = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("{}", e))?
        .json()
        .await
        .map_err(|e| format!("{}", e))?;
    Ok(scheduler_ratings
        .into_iter()
        .map(|r| ReviewAction::Rate {
            description: r.description,
            id: r.id,
        })
        .collect::<Vec<_>>())
}

pub(crate) async fn tag_note(
    note_id: NoteId,
    tag_name: &str,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let request = UpdateNotesRequest {
        selector: NotesSelector::Ids(vec![note_id]),
        data: None,
        parser_id: None,
        keywords: None,
        tags: UpdateTags::ModifyTags {
            tags_to_remove: None,
            tags_to_add: Some(vec![tag_name.to_string()]),
        },
        custom_data: None,
    };
    let url = format!("{}/api/notes", base_url);
    let response = client
        .patch(&url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to add tag to note: {:?}", message));
    }
    let update_response: UpdateNotesResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(update_response.event_id)
}

/// Adds `tag_name` to the card's own tags, which its note doesn't have.
pub(crate) async fn tag_card(
    card_id: CardId,
    tag_name: &str,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let body = UpdateCardsRequest {
        selector: CardsSelector::Ids(vec![card_id]),
        desired_retention: None,
        special_state: None,
        due: None,
        flag: None,
        tags: UpdateTags::ModifyTags {
            tags_to_remove: None,
            tags_to_add: Some(vec![tag_name.to_string()]),
        },
    };
    let response = client
        .patch(format!("{base_url}/api/cards"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("{e}"))?;
    if response.status() != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{e}"))?;
        return Err(format!(
            "Failed to add tag to card: {:?}",
            response_json.get("message")
        ));
    }
    let update_response: UpdateCardsResponse = response.json().await.map_err(|e| format!("{e}"))?;
    Ok(update_response.event_id)
}

pub(crate) async fn note_id_to_cards(
    note_id: NoteId,
    base_url: &str,
    client: &Client,
) -> Result<Vec<CardResponse>, String> {
    let url = format!("{}/api/cards/note_id/{}", base_url, note_id.packed());
    let response = client.get(url).send().await.map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to get cards from note id: {:?}", message));
    }
    let cards: Vec<CardResponse> = response.json().await.map_err(|e| format!("{}", e))?;
    Ok(cards)
}

/// Sends a study action with an `action_id`, sending it again with the same id if no response
/// came back (the server couldn't be reached, or the connection dropped): the server carries it
/// out once however many attempts arrive.
async fn post_study_action(
    request: &SubmitStudyActionRequest,
    base_url: &str,
    client: &Client,
) -> Result<reqwest::Response, String> {
    const RETRY_DELAYS: [std::time::Duration; 2] = [
        std::time::Duration::from_millis(500),
        std::time::Duration::from_secs(2),
    ];
    let url = format!("{}/api/review/submit", base_url);
    let mut delays = RETRY_DELAYS.iter();
    loop {
        match client.post(&url).json(request).send().await {
            Ok(response) => return Ok(response),
            Err(e) if !e.is_builder() && !e.is_redirect() && !e.is_status() => {
                let Some(delay) = delays.next() else {
                    return Err(format!("{e}"));
                };
                tokio::time::sleep(*delay).await;
            }
            Err(e) => return Err(format!("{e}")),
        }
    }
}

pub(crate) async fn bury_card(
    scheduler_name: &str,
    card_id: CardId,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let submit_review_request = SubmitStudyActionRequest {
        scheduler_name: scheduler_name.to_string(),
        action: StudyAction::Bury { card_id },
        action_id: Some(new_action_id()),
    };
    let response = post_study_action(&submit_review_request, base_url, client).await?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to bury card: {:?}", message));
    }
    let submit_response: SubmitStudyActionResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(submit_response.event_id)
}

pub(crate) async fn bury_cards(
    card_ids: &[CardId],
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let body = UpdateCardsRequest {
        selector: CardsSelector::Ids(card_ids.to_vec()),
        desired_retention: None,
        special_state: Some(Some(SpecialStateUpdate::Buried)),
        due: None,
        flag: None,
        tags: UpdateTags::None,
    };
    let url = format!("{}/api/cards", base_url);
    let response = client
        .patch(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to bury cards: {:?}", message));
    }
    let update_response: UpdateCardsResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(update_response.event_id)
}

pub(crate) async fn suspend_note(
    note_id: NoteId,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let cards: Vec<CardResponse> = note_id_to_cards(note_id, base_url, client).await?;
    let card_ids = cards.into_iter().map(|card| card.id).collect::<Vec<_>>();
    suspend_cards(&card_ids, base_url, client).await
}

pub(crate) async fn bury_note(
    note_id: NoteId,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let cards: Vec<CardResponse> = note_id_to_cards(note_id, base_url, client).await?;
    let card_ids = cards
        .into_iter()
        .filter(|card| card.special_state.is_none())
        .map(|card| card.id)
        .collect::<Vec<_>>();
    bury_cards(&card_ids, base_url, client).await
}

pub(crate) async fn suspend_cards(
    card_ids: &[CardId],
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let body = UpdateCardsRequest {
        selector: CardsSelector::Ids(card_ids.to_vec()),
        desired_retention: None,
        special_state: Some(Some(SpecialStateUpdate::Suspended)),
        due: None,
        flag: None,
        tags: UpdateTags::None,
    };
    let url = format!("{}/api/cards", base_url);
    let response = client
        .patch(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to suspend card: {:?}", message));
    }
    let update_response: UpdateCardsResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(update_response.event_id)
}

pub(crate) async fn submit_rating(
    scheduler_name: &str,
    rating_submission: RatingSubmission,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let update_review_request = SubmitStudyActionRequest {
        scheduler_name: scheduler_name.to_string(),
        action: StudyAction::Rate(rating_submission),
        action_id: Some(new_action_id()),
    };
    let response = post_study_action(&update_review_request, base_url, client).await?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to submit rating: {:?}", message));
    }
    let submit_response: SubmitStudyActionResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(submit_response.event_id)
}

pub(crate) async fn forget_card(
    card_id: i64,
    base_url: &str,
    client: &Client,
) -> Result<ForgetCardResponse, String> {
    let url = format!("{}/api/cards/{}/forget", base_url, card_id);
    let response = client
        .post(&url)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    if response.status() != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        return Err(message.to_string());
    }
    let forget_response: ForgetCardResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(forget_response)
}

pub(crate) async fn set_due_date_with_prompt<F>(
    card_ids: F,
    base_url: &str,
    client: &Client,
) -> Result<Option<Option<i64>>, String>
where
    F: Fn(DateTime<Utc>) -> Vec<CardId>,
{
    let prompt = DateSelect::new("Select due date:");
    let date_res = prompt.prompt();
    if let Ok(naive_date) = date_res {
        let naive_dt = naive_date.and_hms_opt(0, 0, 0).unwrap();
        let dt_utc = DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, chrono::Utc);
        let event_id = set_due_date(card_ids(dt_utc), dt_utc, base_url, client).await?;
        return Ok(Some(event_id));
    }
    Ok(None)
}

pub(crate) async fn set_due_date(
    card_ids: Vec<CardId>,
    due_date: DateTime<Utc>,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    let request = UpdateCardsRequest {
        selector: CardsSelector::Ids(card_ids),
        desired_retention: None,
        special_state: None,
        due: Some(due_date),
        flag: None,
        tags: UpdateTags::None,
    };
    let url = format!("{}/api/cards", base_url);
    let response = client
        .patch(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    if response.status() != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        return Err(message.to_string());
    }
    let update_response: UpdateCardsResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(update_response.event_id)
}

pub(super) async fn bury_until_later_today(
    card_id: CardId,
    base_url: &str,
    client: &Client,
) -> Result<Option<i64>, String> {
    // Set special_state to BuriedUntilLaterToday and due = now() (used as burial timestamp for FIFO ordering).
    // Re-pressing this on an already-buried card updates due = now(), pushing it to the back of the queue.
    let request = UpdateCardsRequest {
        selector: CardsSelector::Ids(vec![card_id]),
        desired_retention: None,
        special_state: Some(Some(SpecialStateUpdate::BuriedUntilLaterToday)),
        due: Some(Utc::now()),
        flag: None,
        tags: UpdateTags::None,
    };
    let url = format!("{}/api/cards", base_url);
    let response = client
        .patch(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    if response.status() != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(message.map_or_else(
            || "Failed to bury card until later today".to_string(),
            |m| m.to_string(),
        ));
    }
    let update_response: UpdateCardsResponse =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(update_response.event_id)
}

pub(crate) async fn browse_keyword_notes(
    keyword: &str,
    base_url: &str,
    client: &Client,
) -> Result<(), String> {
    let request = SearchNotesRequest {
        query: format!("linked_to_keyword=\"{}\"", keyword),
        output_type: QueryReturnItemType::Notes,
    };
    let url = format!("{}/api/notes/search", base_url);
    let response = client
        .post(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != reqwest::StatusCode::OK {
        let response_json: serde_json::Value =
            response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json.get("message");
        return Err(format!("Failed to search notes by keyword: {:?}", message));
    }
    let search_response: SearchNotesResponse =
        response.json().await.map_err(|e| format!("{}", e))?;

    let notes = match search_response {
        SearchNotesResponse::Notes(notes) => notes,
        SearchNotesResponse::Cards(_) => {
            return Err("Expected Notes response from search".to_string());
        }
    };

    if notes.is_empty() {
        println!("No notes found with keyword: {}", keyword);
        return Ok(());
    }

    // Another host's raw files are on its machine, so its notes are given by the URLs of their
    // rendered files on it instead
    let local = crate::local::is_local_host(base_url);
    let mut paths: Vec<PathBuf> = Vec::new();
    for (note_response, parser_name) in &notes {
        let path = if local {
            crate::utils::compute_note_raw_path(parser_name, note_response.id)?
        } else {
            let rendered = crate::utils::compute_note_rendered_path(parser_name, note_response.id)?;
            PathBuf::from(crate::local::host_file_url(base_url, &rendered))
        };
        paths.push(path);
    }

    println!("Notes matching keyword '{}':", keyword);
    for path in &paths {
        println!("  {}", path.display());
    }

    let should_copy = inquire::Confirm::new("Copy all filepaths to clipboard?")
        .with_default(false)
        .prompt()
        .unwrap_or(false);

    if should_copy {
        let all_paths: String = paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        copy_to_clipboard(&all_paths)?;
        println!("Filepaths copied to clipboard!");
    }

    Ok(())
}

fn linux_clipboard_command(
    is_wsl: bool,
    is_wayland: bool,
    has_command: impl Fn(&str) -> bool,
) -> Option<(&'static str, &'static [&'static str])> {
    if is_wsl && has_command("clip.exe") {
        return Some(("clip.exe", &[]));
    }
    if is_wayland && has_command("wl-copy") {
        return Some(("wl-copy", &[]));
    }
    if has_command("xclip") {
        return Some(("xclip", &["-selection", "clipboard"]));
    }
    if has_command("xsel") {
        return Some(("xsel", &["--clipboard", "--input"]));
    }
    if has_command("wl-copy") {
        return Some(("wl-copy", &[]));
    }
    None
}

fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let (cmd, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("pbcopy", &[])
    } else if cfg!(target_os = "linux") {
        linux_clipboard_command(
            std::env::var_os("WSL_DISTRO_NAME").is_some(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            crate::utils::command_exists,
        )
        .ok_or_else(|| {
            "No clipboard tool found (install wl-clipboard for Wayland, or xclip/xsel for X11)"
                .to_string()
        })?
    } else if cfg!(target_os = "windows") {
        ("clip", &[])
    } else {
        return Err("Clipboard not supported on this platform".to_string());
    };

    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to run {}: {}", cmd, e))?;

    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to clipboard: {}", e))?;
    }

    let status = child.wait().map_err(|e| format!("{}", e))?;
    if !status.success() {
        return Err(format!("{} exited with {}", cmd, status));
    }
    Ok(())
}

pub(crate) fn format_duration(duration: chrono::Duration) -> String {
    let total_seconds = duration.num_seconds();
    let days = total_seconds / (24 * 3600);
    let hours = (total_seconds % (24 * 3600)) / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    let mut result = Vec::new();
    let mut started = false;

    // Start collecting components from the first non-zero value
    if days > 0 {
        result.push(format!("{}d", days));
        started = true;
    }
    if hours > 0 || started {
        result.push(format!("{}h", hours));
        started = true;
    }
    if minutes > 0 || started {
        result.push(format!("{}m", minutes));
    }
    // Always include seconds
    result.push(format!("{}s", seconds));

    result.join(" ")
}

/// Says how many cards were rated in the timebox just over and how long it took (see
/// `QueueConfig::timebox`), and asks whether to go on. `false` to end the session.
pub(super) fn continue_after_timebox(cards: u32, elapsed: Duration) -> bool {
    let elapsed = chrono::Duration::from_std(elapsed).unwrap_or_default();
    let message = format!(
        "Timebox over: {cards} card{} in {}.",
        if cards == 1 { "" } else { "s" },
        format_duration(elapsed)
    );
    let mut select = inquire::Select::new(&message, vec!["Continue", "End session"]);
    select.vim_mode = true;
    matches!(select.prompt(), Ok("Continue"))
}

pub(super) fn print_recall_duration(recall_duration: Duration) {
    let duration =
        chrono::Duration::from_std(recall_duration).expect("recall_duration fits chrono::Duration");
    println!("Recall Duration: {}", format_duration(duration));
}

pub(super) fn print_rate_duration(rate_duration: Duration) {
    let duration =
        chrono::Duration::from_std(rate_duration).expect("rate_duration fits chrono::Duration");
    println!("Rate Duration: {}", format_duration(duration));
}

pub(super) fn print_cards_left_by_state_and_time_estimate(
    review_card_response: &GetReviewCardResponse,
) {
    if !review_card_response.cards_left_by_state.is_empty() {
        println!("Cards left by state for today:");
        let mut cards_left_by_state = review_card_response
            .cards_left_by_state
            .iter()
            .collect::<Vec<_>>();
        cards_left_by_state.sort_by_key(|(state_id, _)| *state_id);
        for (state_id, count) in cards_left_by_state {
            let indicator = if *state_id == review_card_response.card_state {
                "--> "
            } else {
                "    "
            };
            println!(" {}State {}: {}", indicator, state_id, count);
        }
    }
    println!(
        "Estimated Time Remaining: {}",
        format_duration(review_card_response.time_estimate)
    );
    println!(
        "Estimated Completion Time: {}",
        (Utc::now() + review_card_response.time_estimate)
            .with_timezone(&Local)
            .format("%H:%M:%S %P (%m-%d-%Y)")
    );
}

pub(super) fn print_summary(
    session_start: Instant,
    session_recall_duration: Duration,
    session_rate_duration: Duration,
    cards_studied_count: u32,
    day_stats: Option<StatisticsResponse>,
) {
    if cards_studied_count > 0 {
        let session_duration = chrono::Duration::from_std(session_start.elapsed())
            .expect("session_duration fits chrono::Duration");
        let session_recall_duration = chrono::Duration::from_std(session_recall_duration)
            .expect("session_recall_duration fits chrono::Duration");
        let session_rate_duration = chrono::Duration::from_std(session_rate_duration)
            .expect("session_rate_duration fits chrono::Duration");
        println!();
        println!("--- Session Statistics ---");
        println!("Total Cards Reviewed:   {:?}", cards_studied_count);
        println!(
            "Total Recall Duration:  {}",
            format_duration(session_recall_duration)
        );
        println!(
            "Total Rate Duration:  {}",
            format_duration(session_rate_duration)
        );
        println!(
            "Total Session Duration: {}",
            format_duration(session_duration)
        );
        if let Some(stats) = day_stats {
            let day_cards_studied_count = cards_studied_count + stats.cards_studied_count;
            let day_recall_duration = session_recall_duration + stats.recall_duration;
            let day_rate_duration = session_rate_duration + stats.rate_duration;
            println!();
            println!("--- Day Statistics ---");
            println!("Total Cards Reviewed Today:  {}", day_cards_studied_count);
            println!(
                "Total Recall Duration Today: {}",
                format_duration(day_recall_duration)
            );
            println!(
                "Total Rate Duration Today: {}",
                format_duration(day_rate_duration)
            );
            println!(
                "Total Recall + Rate Duration Today: {}",
                format_duration(day_recall_duration + day_rate_duration)
            );
        }
    }
}

/// Read the final non-empty line of an external command's stdout and parse it
/// as a JSON object of the form `{"score": <f64 in [0,1]>}`. Any other shape
/// is rejected; this is a strict contract — bare floats are not accepted.
pub(super) fn parse_cli_score(stdout: &str) -> Result<f64, String> {
    let last_line = stdout
        .lines()
        .map(|l| l.trim())
        .rfind(|l| !l.is_empty())
        .ok_or_else(|| "CLI exec produced no score on stdout".to_string())?;
    if !last_line.trim_start().starts_with('{') {
        return Err(format!(
            "CLI exec score must be a JSON object (got `{last_line}`). For example, emit \
             `{{\"score\": 0.83}}` as the last non-empty stdout line."
        ));
    }
    let value: Value = serde_json::from_str(last_line)
        .map_err(|e| format!("Could not parse JSON from `{last_line}`: {e}"))?;
    let score = value
        .get("score")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| format!("JSON `{last_line}` is missing a numeric `score` field"))?;
    if !(0.0..=1.0).contains(&score) {
        return Err(format!("CLI exec score {score} is out of range [0, 1]"));
    }
    Ok(score)
}

/// Spawn an external `cli`-parser exec command interactively with a
/// 30-minute timeout. stdin and stderr are inherited so the child (e.g.
/// `poker_trainer`'s `inquire` prompts) can use the TTY directly; stdout is
/// piped and read line-by-line with a 1 MiB cap. Returns (last non-empty
/// stdout line, elapsed wall-clock duration).
///
/// # Trust model
/// `exec` comes from the note's `spares: cli` block and is run through
/// `sh -c` without sanitisation. CLI cards should only be used with notes
/// from trusted sources (i.e. authored by the same user).
pub(super) async fn spawn_cli_exec(exec: &str) -> Result<(String, Duration), String> {
    const MAX_STDOUT_BYTES: usize = 1_048_576; // 1 MiB
    const EXEC_TIMEOUT: Duration = Duration::from_mins(30);

    let exec_owned = exec.to_string();
    let result = tokio::time::timeout(EXEC_TIMEOUT, async move {
        let recall_start = Instant::now();
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(&exec_owned)
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn cli exec `{exec_owned}`: {e}"))?;

        let stdout_handle = child
            .stdout
            .take()
            .ok_or_else(|| "No stdout pipe".to_string())?;

        let mut reader = tokio::io::BufReader::new(stdout_handle);
        let mut line = String::new();
        let mut total_bytes = 0usize;
        let mut last_non_empty_line = String::new();

        loop {
            line.clear();
            let n = reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("Failed to read stdout: {e}"))?;
            if n == 0 {
                break;
            }
            total_bytes += n;
            if total_bytes > MAX_STDOUT_BYTES {
                return Err(format!(
                    "cli exec `{exec_owned}` produced more than {} bytes of stdout",
                    MAX_STDOUT_BYTES
                ));
            }
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                last_non_empty_line = trimmed.to_string();
            }
        }

        let status = child
            .wait()
            .await
            .map_err(|e| format!("Failed to wait on child: {e}"))?;
        let recall_duration = recall_start.elapsed();

        if !status.success() {
            let excerpt = if last_non_empty_line.len() > 256 {
                format!("{}... (truncated)", &last_non_empty_line[..256])
            } else {
                last_non_empty_line.clone()
            };
            return Err(format!(
                "cli exec `{exec_owned}` exited with status {}\nlast stdout line: {}",
                status, excerpt
            ));
        }

        Ok((last_non_empty_line, recall_duration))
    })
    .await;

    result.map_err(|_| {
        format!(
            "cli exec `{exec}` timed out after {}s",
            EXEC_TIMEOUT.as_secs()
        )
    })?
}

/// Fetch a scheduler rating for a `[0, 1]` score via the server's
/// `rating_from_score` endpoint. Returns an error immediately if `score`
/// is not a finite number in `[0, 1]` (defense in depth).
pub(super) async fn get_rating_from_score(
    scheduler_name: &str,
    score: f64,
    base_url: &str,
    client: &Client,
) -> Result<Rating, String> {
    if !score.is_finite() || !(0.0..=1.0).contains(&score) {
        return Err(format!("score {score} is not a finite number in [0, 1]"));
    }
    let url = format!(
        "{}/api/scheduler/{}/rating?score={}",
        base_url, scheduler_name, score
    );
    client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("rating_from_score request failed: {e}"))?
        .json::<Rating>()
        .await
        .map_err(|e| format!("rating_from_score decode failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::parse_cli_score;

    #[test]
    fn parse_score_valid() {
        let result = parse_cli_score("some output\n{\"score\": 0.83}");
        assert!((result.unwrap() - 0.83).abs() < 1e-10);
    }

    #[test]
    fn parse_score_empty_stdout() {
        let result = parse_cli_score("");
        assert!(result.is_err(), "expected error for empty stdout");
    }

    #[test]
    fn parse_score_only_whitespace() {
        let result = parse_cli_score("  \n  \n  ");
        assert!(result.is_err(), "expected error for whitespace-only stdout");
    }

    #[test]
    fn parse_score_bare_float() {
        let result = parse_cli_score("0.83");
        assert!(result.is_err(), "bare floats should be rejected");
    }

    #[test]
    fn parse_score_missing_score_field() {
        let result = parse_cli_score(r#"{"not_score": 0.5}"#);
        assert!(result.is_err(), "expected error for missing score field");
    }

    #[test]
    fn parse_score_string_score() {
        let result = parse_cli_score(r#"{"score": "0.5"}"#);
        assert!(result.is_err(), "expected error for string score");
    }

    #[test]
    fn parse_score_integer_score() {
        let result = parse_cli_score(r#"{"score": 1}"#);
        assert!((result.unwrap() - 1.0).abs() < 1e-10);
    }

    #[test]
    fn parse_score_negative() {
        let result = parse_cli_score(r#"{"score": -0.1}"#);
        assert!(result.is_err(), "expected error for negative score");
    }

    #[test]
    fn parse_score_greater_than_one() {
        let result = parse_cli_score(r#"{"score": 1.5}"#);
        assert!(result.is_err(), "expected error for score > 1");
    }

    #[test]
    fn parse_score_uses_last_non_empty_line() {
        let result = parse_cli_score("line1\n{\"score\": 0.3}\nline2\n  \n{\"score\": 0.9}\n");
        assert!((result.unwrap() - 0.9).abs() < 1e-10);
    }

    #[test]
    fn parse_score_trailing_newline() {
        let result = parse_cli_score("{\"score\": 0.5}\n");
        assert!((result.unwrap() - 0.5).abs() < 1e-10);
    }

    use std::path::Path;

    use super::substitute_placeholders;

    #[test]
    fn placeholder_substitution_basic() {
        let path = Path::new("/tmp/my file.pdf");
        let cmd = substitute_placeholders("sioyek {pdf_file}", path, Some("42:3")).unwrap();
        assert_eq!(cmd, "sioyek '/tmp/my file.pdf'");
    }

    #[test]
    fn placeholder_substitution_with_card_id() {
        let path = Path::new("/tmp/file.pdf");
        let cmd = substitute_placeholders(
            "sioyek {pdf_file} & sleep 0.1 ; sioyek --execute-command 'search({card_id});next_item'",
            path,
            Some("42:3"),
        )
        .unwrap();
        assert_eq!(
            cmd,
            "sioyek '/tmp/file.pdf' & sleep 0.1 ; sioyek --execute-command 'search(42:3);next_item'"
        );
    }

    #[test]
    fn placeholder_substitution_missing_card_id_errors() {
        let path = Path::new("/tmp/file.pdf");
        let result = substitute_placeholders("sioyek {card_id}", path, None);
        assert!(result.is_err());
    }

    #[test]
    fn placeholder_substitution_no_card_id_needed() {
        let path = Path::new("/tmp/file.pdf");
        let cmd = substitute_placeholders("sioyek {pdf_file}", path, None).unwrap();
        assert_eq!(cmd, "sioyek '/tmp/file.pdf'");
    }

    #[test]
    fn placeholder_substitution_single_quote_escape() {
        let path = Path::new("/tmp/it's a file.pdf");
        let cmd = substitute_placeholders("sioyek {pdf_file}", path, None).unwrap();
        assert_eq!(cmd, "sioyek '/tmp/it'\\''s a file.pdf'");
    }

    #[test]
    fn placeholder_substitution_no_op_without_placeholders() {
        let path = Path::new("/tmp/file.pdf");
        let cmd = substitute_placeholders("sioyek", path, None).unwrap();
        assert_eq!(cmd, "sioyek");
    }

    #[test]
    fn linux_clipboard_and_open_selection() {
        use super::linux_clipboard_command;
        use super::linux_open_program;

        assert_eq!(
            linux_clipboard_command(true, false, |c| c == "clip.exe" || c == "xclip"),
            Some(("clip.exe", &[][..]))
        );
        assert_eq!(
            linux_clipboard_command(false, true, |c| c == "wl-copy" || c == "xclip"),
            Some(("wl-copy", &[][..]))
        );
        assert_eq!(
            linux_clipboard_command(false, false, |c| c == "xclip" || c == "xsel"),
            Some(("xclip", &["-selection", "clipboard"][..]))
        );
        assert_eq!(
            linux_clipboard_command(false, false, |c| c == "xsel"),
            Some(("xsel", &["--clipboard", "--input"][..]))
        );
        assert_eq!(linux_clipboard_command(false, false, |_| false), None);

        assert_eq!(linux_open_program(true, |c| c == "wslview"), "wslview");
        assert_eq!(linux_open_program(true, |_| false), "xdg-open");
        assert_eq!(linux_open_program(false, |c| c == "wslview"), "xdg-open");
    }
}
