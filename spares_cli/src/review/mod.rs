use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::time::Duration;
use std::time::Instant;

use audio::AudioPlayer;
use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use clap::Args;
use colored::Colorize;
use inquire::MultiSelect;
use inquire::Select;
use reqwest::Client;
use reqwest::StatusCode;
use serde_json::Value;
use spares_core::adapters::impls::spares::SparesAdapter;
use spares_core::adapters::impls::spares::SparesRequestProcessor;
use spares_core::config::read_external_config;
use spares_core::model::CardId;
use spares_core::model::NoteId;
use spares_core::model::RatingId;
use spares_core::model::TagId;
use spares_core::schedulers::get_default_scheduler_name;
use spares_core::schema::note::NotesSelector;
use spares_core::schema::note::RenderNotesRequest;
use spares_core::schema::review::CardBackRenderedPath;
use spares_core::schema::review::CliReviewInfo;
use spares_core::schema::review::GetReviewCardFilterRequest;
use spares_core::schema::review::GetReviewCardRequest;
use spares_core::schema::review::GetReviewCardResponse;
use spares_core::schema::review::Rating;
use spares_core::schema::review::RatingSubmission;
use spares_core::schema::review::ReviewSnapshotRequest;
use spares_core::schema::review::ReviewSnapshotResponse;
use spares_core::schema::review::StatisticsRequest;
use spares_core::schema::review::StatisticsResponse;
use spares_core::schema::tag::TagResponse;
use spares_core::search::query_has_limit;
use strum::EnumIter;
use strum::IntoEnumIterator;
use strum_macros::Display;
use strum_macros::EnumString;
use tokio::sync::mpsc;
use typed_answer::ask_typed_answers;
use typed_answer::format_typed_answers;
use utils::bury_card;
use utils::bury_note;
use utils::bury_until_later_today;
use utils::close_rendered_file;
use utils::continue_after_timebox;
use utils::format_duration;
use utils::get_rating_from_score;
use utils::get_scheduler_ratings;
use utils::open_rendered_file;
use utils::parse_cli_score;
use utils::print_rate_duration;
use utils::print_recall_duration;
use utils::print_summary;
use utils::spawn_cli_exec;
use utils::submit_rating;
use utils::suspend_cards;
use utils::suspend_note;
use utils::tag_card;
use utils::tag_note;

use crate::card_info::print_card_info;
use crate::import::import_from_files;

mod audio;
pub(crate) mod queue;
mod typed_answer;
pub(crate) mod utils;
use spares_core::parsers::cloze_tag_str;
use spares_core::schema::card::CardResponse;
use spares_core::schema::undo::RedoEventRequest;
use spares_core::schema::undo::UndoEventRequest;
pub(crate) use utils::forget_card;

use crate::review::utils::note_id_to_cards;
use crate::review::utils::set_due_date;
use crate::review::utils::set_due_date_with_prompt;
use crate::utils::print_reverted;
use crate::utils::redo_event;
use crate::utils::undo_event;

#[derive(Args, Debug)]
pub(crate) struct ReviewArgs {
    // Using `Option<FilterArgs>` here instead won't work since they `query` becomes a required parameter.
    #[command(flatten)]
    pub(crate) filter_args: FilterArgs,
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    #[arg(long, env = "SPARES_RENDERED_FILE_OPEN_COMMAND")]
    pub(crate) open_command: Option<String>,
    #[arg(long, env = "SPARES_RENDERED_FILE_OPEN_COMMAND_CARD")]
    pub(crate) open_command_card: Option<String>,
    #[arg(long, env = "SPARES_RENDERED_FILE_CLOSE_COMMAND")]
    pub(crate) close_command: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub(crate) struct FilterArgs {
    /// Filter the cards due today with the supplied query. If the query uses `limit`, e.g.
    /// `(tag=a limit=5) or (tag=b c.state=0 limit=10)`, the due cards it picks are saved to a
    /// filtered tag once per day, and running the same query again later that day resumes it.
    #[arg(short, long)]
    pub(crate) query: Option<String>,
    /// Study a filtered tag with the supplied id
    #[arg(long, conflicts_with_all = ["query", "tag_name"])]
    pub(crate) tag_id: Option<TagId>,
    /// Study a filtered tag with the supplied name
    #[arg(short, long, conflicts_with_all = ["query", "tag_id"])]
    pub(crate) tag_name: Option<String>,
    /// Filter with the search saved under this name (see `spares saved-search`), as `--query`
    #[arg(long, conflicts_with_all = ["query", "tag_id", "tag_name", "goal"])]
    pub(crate) saved: Option<String>,
    /// Filter with the search of the goal with this name (`[goals.<name>]` of the settings), as
    /// `--query`
    #[arg(long, conflicts_with_all = ["query", "tag_id", "tag_name"])]
    pub(crate) goal: Option<String>,
    /// With `--goal`, only the cards of this part of the goal (`[goals.<name>.parts]`)
    #[arg(long, requires = "goal")]
    pub(crate) part: Option<String>,
}

impl FilterArgs {
    /// Replaces `--saved` or `--goal` (and `--part`) by the query they stand for.
    pub(crate) async fn resolve_named_query(
        &mut self,
        base_url: &str,
        client: &Client,
    ) -> Result<(), miette::Error> {
        if let Some(name) = self.saved.take() {
            self.query = Some(crate::saved_search::saved_query(&name, base_url, client).await?);
        } else if let Some(goal) = self.goal.take() {
            let part = self.part.take();
            let query = crate::goal::goal_query(&goal, part.as_deref(), base_url, client).await?;
            self.query = Some(query);
        }
        Ok(())
    }
}

/// The scheduler that rates read-only cards (`read_only` on a preset), whatever the session's is.
pub(crate) const READ_SCHEDULER: &str = "read";

#[derive(Clone, Debug, Display, EnumIter, EnumString, PartialEq)]
enum ReviewAction {
    // Used to avoid accidentally pressing <Enter> twice and submitting a rating of 1 by accident
    #[strum(serialize = "-")]
    Loop,
    Flip,
    #[strum(serialize = "Replay Audio")]
    ReplayAudio,
    #[strum(to_string = "Rate: {description} ({id})")]
    Rate {
        id: RatingId,
        description: String,
    },
    #[strum(serialize = "Open Note")]
    OpenNote,
    #[strum(serialize = "Sync Note")]
    SyncNote,
    #[strum(serialize = "Bury Card")]
    BuryCard,
    #[strum(serialize = "Bury Note (card + siblings)")]
    BuryNote,
    #[strum(serialize = "Bury Until Later Today")]
    BuryUntilLaterToday,
    #[strum(serialize = "Browse Keywords")]
    BrowseKeywords,
    #[strum(serialize = "Open Linked Notes")]
    OpenLinkedNotes,
    #[strum(serialize = "Card Info")]
    CardInfo,
    #[strum(serialize = "Previous Card Info")]
    PreviousCardInfo,
    #[strum(serialize = "Tag to modify later")]
    TagNote,
    /// Asks for a tag for the card, offering the last one given, e.g. to make it read-only
    #[strum(serialize = "Tag Card…")]
    TagCard,
    /// Asks for a tag for the card's note, offering the last one given
    #[strum(serialize = "Tag Note…")]
    TagNoteAs,
    #[strum(serialize = "Forget Card")]
    ForgetCard,
    #[strum(serialize = "Set Card Due Date")]
    SetCardDueDate,
    #[strum(to_string = "Set Card Due Date in {0}")]
    SetCardDueDateIn(String),
    #[strum(serialize = "Set Note Due Date")]
    SetNoteDueDate,
    #[strum(to_string = "Set Note Due Date in {0}")]
    SetNoteDueDateIn(String),
    #[strum(serialize = "Suspend Card")]
    SuspendCard,
    #[strum(serialize = "Suspend Note (card + siblings)")]
    SuspendNote,
    Undo,
    Redo,
    Exit,
}

/// The next card to review, opened. When only learning cards held back by the learn ahead limit
/// are left, waits until the next can be shown, unless the user ends the session with Ctrl-C.
/// `None` once there is nothing left to review today.
async fn get_review_card(
    filter_args: &FilterArgs,
    open_command: Option<&str>,
    base_url: &str,
    client: &Client,
    first: bool,
) -> Result<Option<(GetReviewCardResponse, Option<Child>)>, String> {
    loop {
        if let Some(card) =
            fetch_review_card(filter_args, open_command, base_url, client, first).await?
        {
            return Ok(Some(card));
        }
        let filter = filter_args_to_filter(filter_args, base_url, client).await?;
        let response = client
            .post(format!("{base_url}/api/review/next-available"))
            .json(&GetReviewCardRequest { filter })
            .send()
            .await
            .map_err(|e| format!("{e}"))?;
        if response.status() != StatusCode::OK {
            return Err(format!(
                "Failed to get when the next card can be reviewed: {}",
                response.text().await.unwrap_or_default()
            ));
        }
        let available_at: Option<DateTime<Utc>> =
            response.json().await.map_err(|e| format!("{e}"))?;
        let Some(available_at) = available_at else {
            return Ok(None);
        };
        let wait = available_at - Utc::now();
        println!(
            "Learning cards are due later today. The next can be shown at {} (in {}). Waiting for it, press Ctrl-C to end the session.",
            available_at.with_timezone(&Local).format("%H:%M:%S"),
            format_duration(wait.max(chrono::Duration::seconds(1))),
        );
        tokio::select! {
            () = tokio::time::sleep(wait.to_std().unwrap_or_default()) => {}
            _ = tokio::signal::ctrl_c() => return Ok(None),
        }
    }
}

async fn fetch_review_card(
    filter_args: &FilterArgs,
    open_command: Option<&str>,
    base_url: &str,
    client: &Client,
    first: bool,
) -> Result<Option<(GetReviewCardResponse, Option<Child>)>, String> {
    let url = format!("{}/api/review", base_url);
    let filter = filter_args_to_filter(filter_args, base_url, client).await?;
    let request = GetReviewCardRequest { filter };
    let response = client
        .post(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        return Err(message.to_string());
    }
    let review_card_response: Option<GetReviewCardResponse> = response
        .json::<Option<GetReviewCardResponse>>()
        .await
        .map_err(|e| format!("{}", e))?
        .map(|card| resolve_paths(card, base_url));

    match review_card_response {
        Some(review_card) => {
            let is_cli = review_card.cli.is_some();
            // Open rendered card. CLI cards have no rendered document;
            // their review is driven by an external command spawned later in
            // the loop, so there is nothing to open here.
            let child = if is_cli {
                None
            } else {
                Some(open_rendered_file(
                    review_card.card_front_rendered_path.as_ref(),
                    open_command,
                    Some(&cloze_tag_str(review_card.card_order)),
                    first,
                )?)
            };
            println!("Note Id: {}", review_card.note_id.letters());
            println!("Card Id: {}", review_card.card_id);
            // Shown here, as the rendered card leaves them out. Coloured to stand out from the
            // lines around them, in colours typed answers don't use for right and wrong.
            if !review_card.keywords.is_empty() {
                println!(
                    "Keywords: {}",
                    review_card.keywords.join(", ").cyan().bold()
                );
            }
            if !review_card.tags.is_empty() {
                println!("Tags: {}", review_card.tags.join(", ").magenta().bold());
            }
            if !review_card.card_tags.is_empty() {
                println!(
                    "Card tags: {}",
                    review_card.card_tags.join(", ").magenta().bold()
                );
            }
            if !is_cli {
                let file_name = review_card
                    .card_front_rendered_path
                    .file_name()
                    .map_or_else(|| "<unknown>".to_string(), |f| f.display().to_string());
                println!("Card Front File Name: {file_name:?}");
            }
            utils::print_cards_left_by_state_and_time_estimate(&review_card);

            if is_cli && let Some(cli) = &review_card.cli {
                println!("\n{}", cli.surrounding);
            }

            Ok(Some((review_card, child)))
        }
        // No cards left to review
        None => Ok(None),
    }
}

/// Resolves a limited query or a tag name to a filtered tag id, once, before the session starts.
/// Submissions need the tag id so each card's filtered-tag progress is recorded and it leaves
/// the tag when done, and a limited query must not be re-evaluated on every card fetch.
async fn resolve_filtered_tag_id(
    filter_args: &mut FilterArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), String> {
    if let Some(query) = filter_args.query.as_ref()
        && query_has_limit(query)
    {
        let url = format!("{}/api/review/snapshot", base_url);
        let request = ReviewSnapshotRequest {
            query: query.clone(),
        };
        let response = client
            .post(url)
            .json(&request)
            .send()
            .await
            .map_err(|e| format!("{}", e))?;
        let status = response.status();
        if status != StatusCode::OK {
            let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
            let message = response_json
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown error");
            return Err(message.to_string());
        }
        let snapshot: ReviewSnapshotResponse =
            response.json().await.map_err(|e| format!("{}", e))?;
        let status = if snapshot.rebuilt {
            "built for today"
        } else {
            "resumed from earlier today"
        };
        println!(
            "Reviewing filtered tag `{}` ({status}, {} cards left)",
            snapshot.tag_name, snapshot.card_count
        );
        filter_args.query = None;
        filter_args.tag_id = Some(snapshot.tag_id);
    } else if filter_args.tag_name.is_some()
        && let Some(GetReviewCardFilterRequest::FilteredTag { tag_id }) =
            filter_args_to_filter(filter_args, base_url, client).await?
    {
        filter_args.tag_name = None;
        filter_args.tag_id = Some(tag_id);
    }
    Ok(())
}

async fn filter_args_to_filter(
    filter_args: &FilterArgs,
    base_url: &str,
    client: &Client,
) -> Result<Option<GetReviewCardFilterRequest>, String> {
    if let Some(ref query) = filter_args.query {
        Ok(Some(GetReviewCardFilterRequest::Query(query.clone())))
    } else if let Some(ref tag_name) = filter_args.tag_name {
        let url = format!("{}/api/tags/name/{}", base_url, tag_name);
        let response = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("{}", e))?;
        let status = response.status();
        if status != StatusCode::OK {
            let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
            let message = response_json
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown error");
            return Err(message.to_string());
        }
        let tag_response: TagResponse = response.json().await.map_err(|e| format!("{}", e))?;
        Ok(Some(GetReviewCardFilterRequest::FilteredTag {
            tag_id: tag_response.id,
        }))
    } else {
        Ok(filter_args
            .tag_id
            .map(|tag_id| GetReviewCardFilterRequest::FilteredTag { tag_id }))
    }
}

async fn get_review_card_by_id(
    card_id: spares_core::model::CardId,
    filter: Option<GetReviewCardFilterRequest>,
    base_url: &str,
    client: &Client,
) -> Result<Option<GetReviewCardResponse>, String> {
    let url = format!("{}/api/review/card/{}", base_url, card_id);
    let request = GetReviewCardRequest { filter };
    let response = client
        .post(&url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("{}", e))?;
    let status = response.status();
    if status != StatusCode::OK {
        let response_json: Value = response.json().await.map_err(|e| format!("{}", e))?;
        let message = response_json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        return Err(message.to_string());
    }
    let response: Option<GetReviewCardResponse> =
        response.json().await.map_err(|e| format!("{}", e))?;
    Ok(response.map(|card| resolve_paths(card, base_url)))
}

/// The card's paths for this machine. With the host on this machine, they are in its collection.
/// With another host, its rendered files are given by their URLs on it, as it serves its files
/// directory at `/files`, and its raw files are left as it gave them, since they are on its
/// machine (see [`raw_files_here`]).
fn resolve_paths(card: GetReviewCardResponse, base_url: &str) -> GetReviewCardResponse {
    if crate::local::is_local_host(base_url) {
        return card.resolve_paths();
    }
    let url = |path: PathBuf| PathBuf::from(crate::local::host_file_url(base_url, &path));
    let back_url = |path: CardBackRenderedPath| match path {
        CardBackRenderedPath::CardBack(path) => CardBackRenderedPath::CardBack(url(path)),
        CardBackRenderedPath::Note(path) => CardBackRenderedPath::Note(url(path)),
    };
    GetReviewCardResponse {
        card_front_rendered_path: url(card.card_front_rendered_path),
        card_back_rendered_path: back_url(card.card_back_rendered_path),
        card_front_web_path: card.card_front_web_path.map(url),
        card_back_web_path: card.card_back_web_path.map(back_url),
        ..card
    }
}

/// Whether the raw files of the host at `base_url`'s notes are on this machine, so that they can
/// be opened and synced from here. Says why not when they aren't.
fn raw_files_here(base_url: &str) -> bool {
    let here = crate::local::is_local_host(base_url);
    if !here {
        println!(
            "{base_url} is not the host on this machine, so its cards open from the URLs of their \
             rendered files, and its notes' raw files, on its own machine, can't be opened or \
             synced from here."
        );
    }
    here
}

pub(crate) async fn sync_note(
    note_id: NoteId,
    note_raw_path: &Path,
    parser_name: &str,
    base_url: &str,
    client: &Client,
) -> Result<(), String> {
    let mut adapter = SparesAdapter::new(SparesRequestProcessor::Server);
    let parser = crate::utils::resolve_cli_parser(client, base_url, parser_name)
        .await
        .map_err(|e| format!("Failed to find parser: {e}"))?;

    import_from_files(
        &mut adapter,
        Some(parser.as_ref()),
        None,
        &[note_raw_path],
        false,
        true,
        false,
    )
    .await
    .map_err(|e| format!("Failed to import note: {e}"))?;

    let request = RenderNotesRequest {
        selector: NotesSelector::Ids(vec![note_id]),
        immutable_note_ids: None,
        overridden_output_raw_dir: None,
        include_linked_notes: true,
        include_cards: true,
        generate_rendered: true,
        force_generate_rendered: false,
    };
    let url = format!("{base_url}/api/notes/generate_files");
    let response = client
        .post(&url)
        .json(&request)
        .send()
        .await
        .map_err(|e| format!("Failed to regenerate files: {e}"))?;
    if response.status() != StatusCode::OK {
        let response_json: Value = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse error response: {e}"))?;
        let message = response_json
            .get("message")
            .unwrap_or(&Value::String("Unknown error".to_string()))
            .to_string();
        return Err(message);
    }

    Ok(())
}

async fn build_review_actions(
    scheduler_name: &str,
    set_card_due_date_duration_str: String,
    base_url: &str,
    client: &Client,
) -> Result<Vec<ReviewAction>, String> {
    let mut all_options = ReviewAction::iter()
        .filter(|x| {
            !matches!(
                *x,
                ReviewAction::Rate { .. }
                    | ReviewAction::SetCardDueDateIn(_)
                    | ReviewAction::SetNoteDueDateIn(_)
            )
        })
        .collect::<Vec<_>>();

    // Insert dynamic actions after the manual ones
    if let Some(pos) = all_options
        .iter()
        .position(|x| matches!(x, ReviewAction::SetCardDueDate))
    {
        all_options.insert(
            pos + 1,
            ReviewAction::SetCardDueDateIn(set_card_due_date_duration_str.clone()),
        );
    }
    if let Some(pos) = all_options
        .iter()
        .position(|x| matches!(x, ReviewAction::SetNoteDueDate))
    {
        all_options.insert(
            pos + 1,
            ReviewAction::SetNoteDueDateIn(set_card_due_date_duration_str),
        );
    }

    // Keep the ratings near the top (after the null action) so they are all visible
    all_options.splice(
        2..2,
        get_scheduler_ratings(scheduler_name, base_url, client).await?,
    );

    Ok(all_options)
}

fn spawn_stats_fetch(
    scheduler_name: &str,
    base_url: &str,
    client: &Client,
) -> mpsc::UnboundedReceiver<StatisticsResponse> {
    let (stats_tx, stats_rx) = mpsc::unbounded_channel::<StatisticsResponse>();
    let url = format!("{}/api/review/statistics", base_url);
    let client_clone = client.clone();
    let scheduler_name_clone = scheduler_name.to_string();
    tokio::spawn(async move {
        let request = StatisticsRequest {
            scheduler_name: scheduler_name_clone,
            date: Utc::now(),
            tz: crate::utils::local_timezone(),
        };
        if let Ok(response) = client_clone.post(&url).json(&request).send().await
            && response.status() == StatusCode::OK
            && let Ok(stats) = response.json::<StatisticsResponse>().await
        {
            let _ = stats_tx.send(stats);
        }
    });
    stats_rx
}

async fn setup_cli_card_state(
    review_card_response: &GetReviewCardResponse,
    scheduler_name: &str,
    base_url: &str,
    client: &Client,
) -> Result<(Rating, Duration), String> {
    let CliReviewInfo {
        exec,
        surrounding: _,
    } = review_card_response
        .cli
        .as_ref()
        .ok_or_else(|| "CLI card response missing `cli` field".to_string())?;

    let (stdout, recall_duration) = spawn_cli_exec(exec).await?;
    let score = parse_cli_score(&stdout)?;
    let rating = get_rating_from_score(scheduler_name, score, base_url, client).await?;
    println!("cli score: {:.3} → {}", score, rating.description);
    Ok((rating, recall_duration))
}

/// The actions to offer: `all_options` as they apply to the card, with `read_ratings`, the `read`
/// scheduler's Seen, in place of the session's ratings for a read-only card.
fn build_action_menu(
    all_options: &[ReviewAction],
    card_flipped: bool,
    cli_rating: Option<Rating>,
    has_audio: bool,
    read_ratings: Option<&[ReviewAction]>,
) -> Vec<ReviewAction> {
    let is_cli = cli_rating.is_some();
    let mut options: Vec<ReviewAction> = all_options
        .iter()
        .filter(|x| {
            if matches!(**x, ReviewAction::ReplayAudio) {
                has_audio
            } else if is_cli {
                !matches!(
                    **x,
                    ReviewAction::Flip | ReviewAction::Rate { .. } | ReviewAction::Loop
                )
            } else if card_flipped {
                !matches!(**x, ReviewAction::Flip)
            } else {
                !matches!(**x, ReviewAction::Rate { .. } | ReviewAction::Loop)
            }
        })
        .cloned()
        .collect();
    if let Some(read_ratings) = read_ratings
        && let Some(first) = options
            .iter()
            .position(|x| matches!(x, ReviewAction::Rate { .. }))
    {
        options.retain(|x| !matches!(x, ReviewAction::Rate { .. }));
        options.splice(first..first, read_ratings.iter().cloned());
    }
    if let Some(rating) = cli_rating {
        options.insert(
            0,
            ReviewAction::Rate {
                id: rating.id,
                description: rating.description,
            },
        );
    }
    options
}

/// Result of handling a CLI exec error.
enum CliExecErrorAction {
    Exit,
    Advance,
}

/// Show an error prompt for a failed CLI exec and return the chosen action.
fn handle_cli_exec_error(
    e: &str,
    stats_rx: &mut mpsc::UnboundedReceiver<StatisticsResponse>,
    session_start: Instant,
    session_recall_duration: Duration,
    session_rate_duration: Duration,
    reviewed_cards_count: u32,
) -> CliExecErrorAction {
    println!("Error reviewing cli card: {e}");
    let mut select = Select::new("Action:", vec![ReviewAction::Loop, ReviewAction::Exit]);
    select.vim_mode = true;
    match select.prompt() {
        Ok(ReviewAction::Exit) | Err(_) => {
            let day_stats = stats_rx.try_recv().ok();
            print_summary(
                session_start,
                session_recall_duration,
                session_rate_duration,
                reviewed_cards_count,
                day_stats,
            );
            CliExecErrorAction::Exit
        }
        Ok(_) => CliExecErrorAction::Advance,
    }
}

/// Apply the result of a successful CLI card setup to the review loop state.
#[expect(clippy::too_many_arguments)]
fn apply_cli_setup_state(
    rating: Rating,
    exec_duration: Duration,
    pending_cli_rating: &mut Option<Rating>,
    recall_duration: &mut Option<Duration>,
    session_recall_duration: &mut Duration,
    card_flipped: &mut bool,
    rate_start: &mut Instant,
    rate_duration: &mut Option<Duration>,
) {
    *pending_cli_rating = Some(rating);
    *recall_duration = Some(exec_duration);
    *session_recall_duration += exec_duration;
    print_recall_duration(exec_duration);
    *card_flipped = true;
    *rate_start = Instant::now();
    *rate_duration = None;
}

#[expect(clippy::too_many_lines)]
pub(crate) async fn review_cards(
    mut review_args: ReviewArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), String> {
    review_args
        .filter_args
        .resolve_named_query(base_url, client)
        .await
        .map_err(|e| format!("{e:?}"))?;
    resolve_filtered_tag_id(&mut review_args.filter_args, base_url, client).await?;
    let open_command = review_args.open_command.as_deref();
    let open_command_card = review_args.open_command_card.as_deref();
    let open_command_card_used = open_command_card.or(open_command);
    let close_command = review_args.close_command.as_deref();
    let scheduler_name = &review_args.scheduler_name;
    let tag_id = review_args.filter_args.tag_id;

    let review_card_opt = get_review_card(
        &review_args.filter_args,
        open_command_card_used,
        base_url,
        client,
        true,
    )
    .await?;

    if review_card_opt.is_none() {
        println!("Done");
        return Ok(());
    }

    let (mut review_card_response, mut card_front_rendered_child) = review_card_opt.unwrap();
    let local_config = if spares_core::collection::current().is_some() {
        read_external_config().unwrap_or_default()
    } else {
        spares_core::config::SparesExternalConfig::default()
    };
    let remote_settings: Option<spares_core::settings::SettingsView> =
        match client.get(format!("{base_url}/api/settings")).send().await {
            Ok(resp) if resp.status() == StatusCode::OK => resp.json().await.ok(),
            _ => None,
        };
    let marked_tag_name = remote_settings
        .as_ref()
        .and_then(|s| s.values.get("marked_tag_name").and_then(Value::as_str))
        .map_or(local_config.marked_tag_name, str::to_string);
    let set_card_due_date_duration = remote_settings
        .as_ref()
        .and_then(|s| {
            s.values
                .get("set_card_due_date_duration")
                .and_then(Value::as_i64)
        })
        .map_or(
            local_config.set_card_due_date_duration,
            chrono::Duration::seconds,
        );
    let set_card_due_date_duration_str = format_duration(set_card_due_date_duration);

    let mut all_options = build_review_actions(
        scheduler_name,
        set_card_due_date_duration_str,
        base_url,
        client,
    )
    .await?;
    if !raw_files_here(base_url) {
        all_options.retain(|action| {
            !matches!(
                action,
                ReviewAction::OpenNote | ReviewAction::OpenLinkedNotes | ReviewAction::SyncNote
            )
        });
    }

    // A read-only card is rated Seen, with the `read` scheduler, whatever the session's is
    let read_ratings = get_scheduler_ratings(READ_SCHEDULER, base_url, client).await?;
    // What Tag Card and Tag Note offer
    let mut last_tag = String::new();

    // Spawn background task to fetch day statistics
    let mut stats_rx = spawn_stats_fetch(scheduler_name, base_url, client);

    let session_start = Instant::now();
    // The timebox under way, if there are timeboxes: when it started and the cards rated in it
    let timebox = remote_settings
        .as_ref()
        .and_then(|s| {
            s.values
                .get("queue")
                .and_then(|q| q.get("timebox"))
                .and_then(Value::as_u64)
                .map(Duration::from_secs)
        })
        .or_else(|| local_config.queue.timebox.and_then(|t| t.to_std().ok()));
    let mut timebox_start = Instant::now();
    let mut timebox_cards = 0;
    let mut session_recall_duration = Duration::default();
    let mut session_rate_duration = Duration::default();
    let mut reviewed_cards_count = 0;
    let mut card_back_rendered_child: Option<Child> = None;
    let mut card_flipped = false;
    let mut advance_review_card = false;

    let mut recall_start = Instant::now();
    let mut recall_duration = None;
    let mut rate_start = Instant::now();
    let mut rate_duration = None;
    let mut last_action_event_id: Option<i64> = None;
    let mut last_action_was_rating = false;
    // The undo event to redo, and whether it undid a rating. Cleared by any new action.
    let mut last_undo: Option<(i64, bool)> = None;
    let mut pending_cli_rating: Option<Rating> = None;
    // What was typed into each blank of the card's typed answer, and whether it was asked for since
    // the card front was shown
    let mut typed_answers: Vec<String> = Vec::new();
    let mut typed_answers_asked = false;
    // The card rated last, for Previous Card Info
    let mut previous_card_id: Option<CardId> = None;
    // Clips are paths on the host's machine, so with another host they are downloaded from it
    let clip_host = (!crate::local::is_local_host(base_url)).then(|| {
        let cache_dir = if spares_core::collection::current().is_some() {
            spares_core::config::get_cache_dir()
        } else {
            std::env::temp_dir().join("spares-cli-cache")
        };
        audio::ClipHost::new(base_url, client.clone(), cache_dir.join("audio-clips"))
    });
    let mut audio_player = AudioPlayer::new(
        &local_config.audio_player,
        local_config.tts_command.as_deref(),
        clip_host,
    );
    // The card and side whose audio clips were played last, so each is autoplayed once when shown
    let mut audio_played_for: Option<(CardId, bool)> = None;

    if review_card_response.cli.is_some() {
        match setup_cli_card_state(&review_card_response, scheduler_name, base_url, client).await {
            Ok((rating, exec_duration)) => {
                apply_cli_setup_state(
                    rating,
                    exec_duration,
                    &mut pending_cli_rating,
                    &mut recall_duration,
                    &mut session_recall_duration,
                    &mut card_flipped,
                    &mut rate_start,
                    &mut rate_duration,
                );
            }
            Err(e) => {
                if matches!(
                    handle_cli_exec_error(
                        e.as_str(),
                        &mut stats_rx,
                        session_start,
                        session_recall_duration,
                        session_rate_duration,
                        reviewed_cards_count,
                    ),
                    CliExecErrorAction::Exit,
                ) {
                    return Ok(());
                }
                advance_review_card = true;
            }
        }
    }

    loop {
        if advance_review_card {
            println!();
            println!();
            // Opening the card's raw file is not useful since edits must be made to the note, not the
            // card. Opening the note's raw file and the card's rendered file is more useful.
            let review_card_opt = get_review_card(
                &review_args.filter_args,
                open_command,
                base_url,
                client,
                false,
            )
            .await?;
            recall_start = Instant::now();
            recall_duration = None;
            if review_card_opt.is_none() {
                println!("Done");
                let day_stats = stats_rx.try_recv().ok();
                print_summary(
                    session_start,
                    session_recall_duration,
                    session_rate_duration,
                    reviewed_cards_count,
                    day_stats,
                );
                return Ok(());
            }
            (review_card_response, card_front_rendered_child) = review_card_opt.unwrap();

            pending_cli_rating = None;
            card_flipped = false;
            typed_answers.clear();
            typed_answers_asked = false;
            if review_card_response.cli.is_some() {
                match setup_cli_card_state(&review_card_response, scheduler_name, base_url, client)
                    .await
                {
                    Ok((rating, exec_duration)) => {
                        apply_cli_setup_state(
                            rating,
                            exec_duration,
                            &mut pending_cli_rating,
                            &mut recall_duration,
                            &mut session_recall_duration,
                            &mut card_flipped,
                            &mut rate_start,
                            &mut rate_duration,
                        );
                    }
                    Err(e) => {
                        if matches!(
                            handle_cli_exec_error(
                                e.as_str(),
                                &mut stats_rx,
                                session_start,
                                session_recall_duration,
                                session_rate_duration,
                                reviewed_cards_count,
                            ),
                            CliExecErrorAction::Exit,
                        ) {
                            return Ok(());
                        }
                        advance_review_card = true;
                        continue;
                    }
                }
            }
        }
        if audio_played_for != Some((review_card_response.card_id, card_flipped)) {
            audio_player.autoplay(review_card_response.audio.as_ref(), card_flipped);
            audio_played_for = Some((review_card_response.card_id, card_flipped));
        }
        if !card_flipped
            && !typed_answers_asked
            && let Some(info) = &review_card_response.typed_answer
        {
            typed_answers = ask_typed_answers(info, &typed_answers);
            typed_answers_asked = true;
        }
        // Ask user for action
        let options = build_action_menu(
            &all_options,
            card_flipped,
            pending_cli_rating.clone(),
            review_card_response.audio.is_some(),
            review_card_response
                .read_only
                .then_some(read_ratings.as_slice()),
        );
        let mut select = Select::new("Action:", options);
        select.vim_mode = true;
        select.page_size = 10;
        let Ok(chosen_action) = select.prompt() else {
            let day_stats = stats_rx.try_recv().ok();
            print_summary(
                session_start,
                session_recall_duration,
                session_rate_duration,
                reviewed_cards_count,
                day_stats,
            );
            return Ok(());
        };

        advance_review_card = false;
        // Like an editor, a new action clears what can be redone
        if !matches!(
            chosen_action,
            ReviewAction::Loop
                | ReviewAction::Flip
                | ReviewAction::ReplayAudio
                | ReviewAction::OpenNote
                | ReviewAction::BrowseKeywords
                | ReviewAction::OpenLinkedNotes
                | ReviewAction::CardInfo
                | ReviewAction::PreviousCardInfo
                | ReviewAction::Undo
                | ReviewAction::Redo
                | ReviewAction::Exit
        ) {
            last_undo = None;
        }
        match &chosen_action {
            ReviewAction::Loop => {}
            ReviewAction::ReplayAudio => {
                audio_player.replay(review_card_response.audio.as_ref(), card_flipped);
            }
            ReviewAction::Rate {
                description: _,
                id: rating_id,
            } => {
                card_flipped = false;

                // Close card back
                if let Some(mut child) = card_back_rendered_child.take() {
                    close_rendered_file(&mut child, close_command, false)?;
                }

                // Rate duration
                let rate_duration_local = rate_duration.unwrap_or(rate_start.elapsed());
                session_rate_duration += rate_duration_local;
                print_rate_duration(rate_duration_local);

                reviewed_cards_count += 1;

                let rating_submission = RatingSubmission {
                    card_id: review_card_response.card_id,
                    rating: *rating_id,
                    recall_duration: chrono::Duration::from_std(
                        recall_duration.expect("recall_duration set before Rate"),
                    )
                    .expect("recall_duration fits chrono::Duration"),
                    rate_duration: chrono::Duration::from_std(rate_duration_local)
                        .expect("rate_duration_local fits chrono::Duration"),
                    tag_id,
                };
                let rating_scheduler = if review_card_response.read_only {
                    READ_SCHEDULER
                } else {
                    scheduler_name
                };
                last_action_event_id =
                    submit_rating(rating_scheduler, rating_submission, base_url, client).await?;
                last_action_was_rating = true;
                previous_card_id = Some(review_card_response.card_id);

                timebox_cards += 1;
                if let Some(timebox) = timebox
                    && timebox_start.elapsed() >= timebox
                {
                    if !continue_after_timebox(timebox_cards, timebox_start.elapsed()) {
                        let day_stats = stats_rx.try_recv().ok();
                        print_summary(
                            session_start,
                            session_recall_duration,
                            session_rate_duration,
                            reviewed_cards_count,
                            day_stats,
                        );
                        return Ok(());
                    }
                    timebox_start = Instant::now();
                    timebox_cards = 0;
                }

                // Advance to next review card
                advance_review_card = true;

                // Close card
                // This is done after the new card is opened to ensure the file viewer
                // always has at least 1 open tab. That way the screen doesn't flash.
                // close_rendered_file(&old_card_rendered_path);
            }
            ReviewAction::Flip => {
                card_flipped = true;

                // Close card
                if let Some(child) = card_front_rendered_child.as_mut() {
                    close_rendered_file(child, close_command, false)?;
                }

                // Open card back to see answer
                // The duration is calculated before the card back is opened since the user already
                // recalled (or failed to recall) the card at this point. Flipping the card just
                // allows them to check if they are correct. This extra time should not count
                // towards the duration.
                // This is only done if the `recall_duation.is_none()` because a user might do
                // `StartReview -> OpenNote -> Flip -> RateX` in which case the duration is already
                // recorded during `OpenNote`.
                if recall_duration.is_none() {
                    recall_duration = Some(recall_start.elapsed());
                    let rd = recall_duration.expect("recall_duration set in Flip guard");
                    session_recall_duration += rd;
                    print_recall_duration(rd);
                }
                if let Some(info) = &review_card_response.typed_answer {
                    println!("{}", format_typed_answers(info, &typed_answers));
                }
                let card_back_rendered_path = match &review_card_response.card_back_rendered_path {
                    CardBackRenderedPath::CardBack(path_buf)
                    | CardBackRenderedPath::Note(path_buf) => path_buf,
                };
                card_back_rendered_child = Some(open_rendered_file(
                    card_back_rendered_path,
                    open_command_card_used,
                    Some(&cloze_tag_str(review_card_response.card_order)),
                    false,
                )?);
                rate_start = Instant::now();
                rate_duration = None;
            }
            ReviewAction::OpenNote => {
                // If the note is viewed before the card is flipped, then the answer is revealed.
                // This means that the user already recalled (or failed to recall) the card at this
                // point.
                if card_flipped {
                    // If the card is flipped, then the rate duration is started. We want to stop
                    // recording now since the user is editting the note. This will take time and
                    // not be representative of time spent every review.
                    rate_duration = Some(rate_start.elapsed());
                } else {
                    recall_duration = Some(recall_start.elapsed());
                    let rd = recall_duration.expect("recall_duration set in OpenNote guard");
                    session_recall_duration += rd;
                    print_recall_duration(rd);
                }
                let open_note_res = open::that_detached(&review_card_response.note_raw_path);
                if let Err(e) = open_note_res {
                    println!("{}", e);
                }
            }
            ReviewAction::BrowseKeywords => {
                if review_card_response.keywords.is_empty() {
                    println!("No keywords found.");
                } else {
                    let keyword_select =
                        Select::new("Select a keyword:", review_card_response.keywords.clone());
                    if let Ok(selected_keyword) = keyword_select.prompt() {
                        utils::browse_keyword_notes(&selected_keyword, base_url, client).await?;
                    }
                }
            }
            ReviewAction::CardInfo => {
                println!("Card Info (card {}):", review_card_response.card_id);
                print_card_info(review_card_response.card_id, base_url, client).await?;
            }
            ReviewAction::PreviousCardInfo => match previous_card_id {
                Some(card_id) => {
                    println!("Previous Card Info (card {}):", card_id);
                    print_card_info(card_id, base_url, client).await?;
                }
                None => println!("No card has been rated yet."),
            },
            ReviewAction::OpenLinkedNotes => {
                if review_card_response.linked_notes.is_empty() {
                    println!("No linked notes found.");
                } else {
                    let options = review_card_response
                        .linked_notes
                        .iter()
                        .map(|ln| format!("{} ({})", ln.searched_keyword, ln.note_id.letters()))
                        .collect::<Vec<_>>();
                    let mut multi_select =
                        MultiSelect::new("Select linked notes to open:", options.clone());
                    multi_select.vim_mode = true;
                    if let Ok(selected_labels) = multi_select.prompt() {
                        for label in &selected_labels {
                            if let Some(idx) = options.iter().position(|o| o == label) {
                                let path = &review_card_response.linked_notes[idx].note_raw_path;
                                if let Err(e) = open::that_detached(path) {
                                    println!("{}", e);
                                }
                            }
                        }
                    }
                }
            }
            ReviewAction::BuryCard
            | ReviewAction::BuryNote
            | ReviewAction::SuspendCard
            | ReviewAction::SuspendNote
            | ReviewAction::ForgetCard
            | ReviewAction::SetCardDueDate
            | ReviewAction::SetCardDueDateIn(_)
            | ReviewAction::SetNoteDueDate
            | ReviewAction::SetNoteDueDateIn(_)
            | ReviewAction::BuryUntilLaterToday => {
                last_action_was_rating = false;
                match &chosen_action {
                    ReviewAction::BuryCard => {
                        last_action_event_id = bury_card(
                            scheduler_name,
                            review_card_response.card_id,
                            base_url,
                            client,
                        )
                        .await?;
                    }
                    ReviewAction::BuryNote => {
                        last_action_event_id =
                            bury_note(review_card_response.note_id, base_url, client).await?;
                    }
                    ReviewAction::SuspendCard => {
                        last_action_event_id =
                            suspend_cards(&[review_card_response.card_id], base_url, client)
                                .await?;
                    }
                    ReviewAction::SuspendNote => {
                        last_action_event_id =
                            suspend_note(review_card_response.note_id, base_url, client).await?;
                    }
                    ReviewAction::ForgetCard => {
                        let forget_response =
                            forget_card(review_card_response.card_id, base_url, client).await?;
                        last_action_event_id = forget_response.event_id;
                        println!("Card forgotten (scheduling reset):");
                        println!("{:#?}", forget_response.card);
                    }
                    ReviewAction::SetCardDueDate => {
                        let result = set_due_date_with_prompt(
                            |_| vec![review_card_response.card_id],
                            base_url,
                            client,
                        )
                        .await?;
                        match result {
                            None => continue,
                            Some(event_id) => {
                                last_action_event_id = event_id;
                                println!("Due date updated.");
                            }
                        }
                    }
                    ReviewAction::SetCardDueDateIn(_) => {
                        let due_date = Utc::now() + set_card_due_date_duration;
                        last_action_event_id = set_due_date(
                            vec![review_card_response.card_id],
                            due_date,
                            base_url,
                            client,
                        )
                        .await?;
                        println!("Due date updated.");
                    }
                    ReviewAction::SetNoteDueDate => {
                        let cards: Vec<CardResponse> =
                            note_id_to_cards(review_card_response.note_id, base_url, client)
                                .await?;
                        let result = set_due_date_with_prompt(
                            |dt| {
                                cards
                                    .iter()
                                    .filter(|card| card.due <= dt)
                                    .map(|card| card.id)
                                    .collect::<Vec<_>>()
                            },
                            base_url,
                            client,
                        )
                        .await?;
                        match result {
                            None => continue,
                            Some(event_id) => {
                                last_action_event_id = event_id;
                                println!("Due date updated.");
                            }
                        }
                    }
                    ReviewAction::SetNoteDueDateIn(_) => {
                        let cards: Vec<CardResponse> =
                            note_id_to_cards(review_card_response.note_id, base_url, client)
                                .await?;
                        let due_date = Utc::now() + set_card_due_date_duration;
                        let card_ids = cards
                            .into_iter()
                            .filter(|card| card.due <= due_date)
                            .map(|card| card.id)
                            .collect::<Vec<_>>();
                        last_action_event_id =
                            set_due_date(card_ids, due_date, base_url, client).await?;
                        println!("Due date updated.");
                    }
                    ReviewAction::BuryUntilLaterToday => {
                        last_action_event_id =
                            bury_until_later_today(review_card_response.card_id, base_url, client)
                                .await?;
                        println!("Card due date set to end of today.");
                    }
                    _ => unreachable!(),
                }
                if card_flipped {
                    // Close card back
                    if let Some(mut child) = card_back_rendered_child.take() {
                        close_rendered_file(&mut child, close_command, false)?;
                    }
                } else {
                    // Close card front
                    if let Some(child) = card_front_rendered_child.as_mut() {
                        close_rendered_file(child, close_command, false)?;
                    }
                }
                card_flipped = false;

                // Advance to next review card
                advance_review_card = true;
            }
            ReviewAction::TagNote => {
                last_action_event_id = tag_note(
                    review_card_response.note_id,
                    &marked_tag_name,
                    base_url,
                    client,
                )
                .await?;
                last_action_was_rating = false;
            }
            ReviewAction::TagCard | ReviewAction::TagNoteAs => {
                let on_card = matches!(chosen_action, ReviewAction::TagCard);
                let Ok(tag) = inquire::Text::new(if on_card {
                    "Tag for the card:"
                } else {
                    "Tag for the note:"
                })
                .with_initial_value(&last_tag)
                .prompt() else {
                    continue;
                };
                let tag = tag.trim().to_string();
                if tag.is_empty() {
                    continue;
                }
                last_action_event_id = if on_card {
                    tag_card(review_card_response.card_id, &tag, base_url, client).await?
                } else {
                    tag_note(review_card_response.note_id, &tag, base_url, client).await?
                };
                last_action_was_rating = false;
                println!("{} tagged `{tag}`.", if on_card { "Card" } else { "Note" });
                last_tag = tag;
                // The tag may have made the card read-only, or no longer
                let filter = filter_args_to_filter(&review_args.filter_args, base_url, client)
                    .await
                    .ok()
                    .flatten();
                if let Ok(Some(refreshed)) =
                    get_review_card_by_id(review_card_response.card_id, filter, base_url, client)
                        .await
                {
                    if refreshed.read_only != review_card_response.read_only {
                        println!(
                            "The card is {} now.",
                            if refreshed.read_only {
                                "read-only: rated Seen"
                            } else {
                                "no longer read-only"
                            }
                        );
                    }
                    review_card_response.read_only = refreshed.read_only;
                    review_card_response.tags = refreshed.tags;
                    review_card_response.card_tags = refreshed.card_tags;
                }
            }
            ReviewAction::SyncNote => {
                println!("Syncing note...");

                // Phase 1: Import (DB update) — await inline so that get_review_card_by_id
                // sees the latest state before we re-prompt.
                let mut adapter = SparesAdapter::new(SparesRequestProcessor::Server);
                let parser = crate::utils::resolve_cli_parser(
                    client,
                    base_url,
                    &review_card_response.parser_name,
                )
                .await
                .map_err(|e| format!("Failed to find parser: {e}"))?;

                import_from_files(
                    &mut adapter,
                    Some(parser.as_ref()),
                    None,
                    &[review_card_response.note_raw_path.as_path()],
                    false,
                    true,
                    false,
                )
                .await
                .map_err(|e| format!("Failed to import note: {e}"))?;

                let note_id = review_card_response.note_id;

                // Check whether the current card still exists after the import.
                let active_filter = match filter_args_to_filter(
                    &review_args.filter_args,
                    base_url,
                    client,
                )
                .await
                {
                    Ok(f) => f,
                    Err(e) => {
                        println!(
                            "Warning: Could not resolve filter context: {e}. Refreshing card without filter context."
                        );
                        None
                    }
                };
                match get_review_card_by_id(
                    review_card_response.card_id,
                    active_filter,
                    base_url,
                    client,
                )
                .await
                {
                    Ok(Some(new_response)) => {
                        println!(
                            "[Note Id: {}] Current card refreshed after sync (card order may have changed).",
                            note_id.letters()
                        );
                        let is_cli = new_response.cli.is_some();
                        if card_flipped {
                            if let Some(mut child) = card_back_rendered_child.take() {
                                close_rendered_file(&mut child, close_command, false)?;
                            }
                            if !is_cli {
                                let back_path = match &new_response.card_back_rendered_path {
                                    CardBackRenderedPath::CardBack(p)
                                    | CardBackRenderedPath::Note(p) => p.clone(),
                                };
                                card_back_rendered_child = Some(open_rendered_file(
                                    &back_path,
                                    open_command_card_used,
                                    Some(&cloze_tag_str(new_response.card_order)),
                                    false,
                                )?);
                            }
                        } else {
                            if let Some(child) = card_front_rendered_child.as_mut() {
                                close_rendered_file(child, close_command, false)?;
                            }
                            if !is_cli {
                                card_front_rendered_child = Some(open_rendered_file(
                                    &new_response.card_front_rendered_path,
                                    open_command_card_used,
                                    Some(&cloze_tag_str(new_response.card_order)),
                                    false,
                                )?);
                            }
                        }
                        review_card_response = new_response;
                        utils::print_cards_left_by_state_and_time_estimate(&review_card_response);
                    }
                    Ok(None) => {
                        println!(
                            "[Note Id: {}] Current card was deleted during sync. Advancing to next card.",
                            note_id.letters()
                        );
                        if card_flipped {
                            if let Some(mut child) = card_back_rendered_child.take() {
                                close_rendered_file(&mut child, close_command, false)?;
                            }
                        } else if let Some(child) = card_front_rendered_child.as_mut() {
                            close_rendered_file(child, close_command, false)?;
                        }
                        card_flipped = false;
                        advance_review_card = true;
                    }
                    Err(e) => {
                        println!(
                            "[Note Id: {}] Failed to refresh card after sync: {}",
                            note_id.letters(),
                            e
                        );
                    }
                }

                // Phase 2: File rendering — spawn in background (slower, non-blocking).
                let base_url_string = base_url.to_string();
                let client_clone = client.clone();
                tokio::spawn(async move {
                    let request = RenderNotesRequest {
                        selector: NotesSelector::Ids(vec![note_id]),
                        immutable_note_ids: None,
                        overridden_output_raw_dir: None,
                        include_linked_notes: true,
                        include_cards: true,
                        generate_rendered: true,
                        force_generate_rendered: false,
                    };
                    let url = format!("{base_url_string}/api/notes/generate_files");
                    let response = client_clone.post(&url).json(&request).send().await;
                    match response {
                        Ok(resp) => {
                            let status = resp.status();
                            if status != StatusCode::OK {
                                match resp.json::<Value>().await {
                                    Ok(json) => {
                                        let msg = json
                                            .get("message")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Unknown error");
                                        eprintln!(
                                            "[Note Id: {}] Failed to regenerate files: {msg}",
                                            note_id.letters()
                                        );
                                    }
                                    Err(parse_err) => {
                                        eprintln!(
                                            "[Note Id: {}] Failed to regenerate files (status={}, parse_error={})",
                                            note_id.letters(),
                                            status,
                                            parse_err
                                        );
                                    }
                                }
                            }
                        }
                        Err(e) => eprintln!(
                            "[Note Id: {}] Failed to regenerate files: {e}",
                            note_id.letters()
                        ),
                    }
                });
            }
            ReviewAction::Undo => {
                if card_flipped && pending_cli_rating.is_none() {
                    // Close card back
                    if let Some(mut child) = card_back_rendered_child.take() {
                        close_rendered_file(&mut child, close_command, false)?;
                    }

                    // Reopen card front for the current card
                    card_front_rendered_child = Some(open_rendered_file(
                        &review_card_response.card_front_rendered_path,
                        open_command_card_used,
                        Some(&cloze_tag_str(review_card_response.card_order)),
                        false,
                    )?);

                    card_flipped = false;
                    // The typed answers can be changed before flipping again
                    typed_answers_asked = false;

                    // Reset stopwatches: undo the flip by removing the recorded recall duration
                    // and restarting the recall timer from now.
                    if let Some(d) = recall_duration.take() {
                        session_recall_duration = session_recall_duration.saturating_sub(d);
                    }
                    recall_start = Instant::now();
                    rate_duration = None;
                } else {
                    // Close card front
                    if let Some(child) = card_front_rendered_child.as_mut() {
                        close_rendered_file(child, close_command, false)?;
                    }

                    // Undo the latest review action, using the tracked event id so that
                    // background syncs in another window don't cause the wrong event to be undone.
                    let request = UndoEventRequest {
                        event_id: last_action_event_id.take(),
                        undo_group: true,
                    };
                    let undo_response_opt = undo_event(base_url, client, request).await?;
                    match undo_response_opt {
                        Some(undo_response) => {
                            print_reverted("Undone", &undo_response.undone_events);
                            last_undo = undo_response
                                .undo_event_ids
                                .first()
                                .map(|id| (*id, last_action_was_rating));
                        }
                        None => {
                            println!("No event to undo.");
                        }
                    }

                    if last_action_was_rating {
                        reviewed_cards_count = reviewed_cards_count.saturating_sub(1);
                        // The rated card is back on screen, and the one rated before it isn't
                        // tracked
                        previous_card_id = None;
                    }
                    last_action_was_rating = false;

                    // Advance to next review card which will be the previous card
                    advance_review_card = true;
                }
            }
            ReviewAction::Redo => {
                let Some((undo_event_id, was_rating)) = last_undo.take() else {
                    println!("Nothing to redo.");
                    continue;
                };
                if card_flipped && let Some(mut child) = card_back_rendered_child.take() {
                    close_rendered_file(&mut child, close_command, false)?;
                }
                if let Some(child) = card_front_rendered_child.as_mut() {
                    close_rendered_file(child, close_command, false)?;
                }
                card_flipped = false;

                let request = RedoEventRequest {
                    event_id: Some(undo_event_id),
                    redo_group: true,
                };
                match redo_event(base_url, client, request).await? {
                    Some(redo_response) => {
                        print_reverted("Redone", &redo_response.redone_events);
                        // So that undo reverses exactly this redo
                        last_action_event_id = redo_response.redo_event_ids.first().copied();
                        last_action_was_rating = was_rating;
                        if was_rating {
                            reviewed_cards_count += 1;
                            // The card on screen is the one whose rating was undone
                            previous_card_id = Some(review_card_response.card_id);
                        }
                    }
                    None => {
                        println!("No event to redo.");
                    }
                }

                // The redone action moved the card on again
                advance_review_card = true;
            }
            ReviewAction::Exit => {
                if let Some(child) = card_front_rendered_child.as_mut() {
                    close_rendered_file(child, close_command, true)?;
                }
                if let Some(mut child) = card_back_rendered_child {
                    close_rendered_file(&mut child, close_command, true)?;
                }
                let day_stats = stats_rx.try_recv().ok();
                print_summary(
                    session_start,
                    session_recall_duration,
                    session_rate_duration,
                    reviewed_cards_count,
                    day_stats,
                );
                return Ok(());
            }
        }
    }
}
