use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;
use std::path::PathBuf;

use chrono::DateTime;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use indoc::formatdoc;
use itertools::Itertools;
use log::info;
use log::warn;
use serde_json::Value;
use serde_json::to_value;
use sqlx::AssertSqlSafe;
use sqlx::FromRow;
use sqlx::Sqlite;
use sqlx::SqliteConnection;
use sqlx::sqlite::SqlitePool;

use super::note::delete_empty_tags_on;
use crate::ALLOWED_F64_ERROR;
use crate::Error;
use crate::LibraryError;
use crate::SchedulerErrorKind;
use crate::TagErrorKind;
use crate::api::browser_render::add_browser_render_sources;
use crate::api::browser_render::add_device_sources;
use crate::api::browser_render::load_review_card;
use crate::api::buried_tag::count_bury;
use crate::api::buried_tag::reset_bury_count;
use crate::api::buried_tag::tag_buried_cards_on;
use crate::api::card::build_update_card_payload;
use crate::api::card::create_card_tags;
use crate::api::card::unbury_cards_logged_as;
use crate::api::fetch_review_logs_for_replay;
use crate::api::goal::keep_due_for_goals;
use crate::api::note::get_render_note_data;
use crate::api::note::render_note_data_to_generate_files_request;
use crate::api::note::update_notes;
use crate::api::note_position::ensure_note_positions;
use crate::api::note_position::ensure_note_positions_in;
use crate::api::preset::CardConfigs;
use crate::api::preset::PresetLimitsLeft;
use crate::api::preset::cap_counts;
use crate::api::preset::cards_with_preset;
use crate::api::preset::limited_preset_sql;
use crate::api::preset::preset_index;
use crate::api::preset::resolve_preset_queries;
use crate::api::queue::QueueCaps;
use crate::api::queue::linked_notes_clause;
use crate::api::queue::matching_cards_sql;
use crate::api::queue::queue_order_by;
use crate::api::queue::waiting_on_links;
use crate::api::statistics::local_time::Zone;
use crate::api::study_pace::MIN_CARD_REVIEWS;
use crate::api::study_pace::StudyPaces;
use crate::api::study_pace::pace_answer_seconds;
use crate::api::tag::create_tag;
use crate::api::tag::restore_review_tags;
use crate::api::undo::insert_events;
use crate::api::undo::insert_events_on;
use crate::api::undo::join_event_group;
use crate::api::undo::payloads::DeletedTag;
use crate::api::undo::payloads::FilteredTagExit;
use crate::api::undo::payloads::RateCardPayload;
use crate::api::undo::payloads::Transition;
use crate::api::undo::payloads::UpdateCardPayload;
use crate::api::validate_bury_target;
use crate::config::BuryNewSiblings;
use crate::config::LeechAction;
use crate::config::LeechConfig;
use crate::config::QueuePreset;
use crate::config::SparesExternalConfig;
use crate::config::get_files_dir;
use crate::config::read_external_config;
use crate::config::read_internal_config;
use crate::config::resolve_in_files_dir;
use crate::config::write_internal_config;
use crate::helpers::get_start_end_local_date;
use crate::helpers::study_date;
use crate::ids::IdTable;
use crate::ids::next_id;
use crate::model::Card;
use crate::model::CardId;
use crate::model::EventType;
use crate::model::NoteId;
use crate::model::RatingId;
use crate::model::ReviewLog;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::StateId;
use crate::model::Tag;
use crate::model::TagId;
use crate::notes_vcs;
use crate::parsers::BackType;
use crate::parsers::CardData;
use crate::parsers::ClozeHiddenReplacement;
use crate::parsers::NotePart;
use crate::parsers::Parseable;
use crate::parsers::RenderOutputDirectoryType;
use crate::parsers::audio::card_audio;
use crate::parsers::cli::compute_surrounding_text;
use crate::parsers::cli::parse_cli_data;
use crate::parsers::generate_files::CardSide;
use crate::parsers::generate_files::RenderOutputType;
use crate::parsers::get_all_parsers;
use crate::parsers::get_cards;
use crate::parsers::get_output_raw_dir;
use crate::parsers::has_web_render_file;
use crate::parsers::image_occlusion::ImageOcclusionData;
use crate::parsers::image_occlusion::cloze_count;
use crate::parsers::image_occlusion::image_occlusion_caption;
use crate::parsers::image_occlusion::masks_on_back;
use crate::parsers::image_occlusion::unmasked_overlay_svg;
use crate::parsers::tts::TtsSetting;
use crate::parsers::typed_answer::typed_answer_info;
use crate::parsers::web_render_filepath;
use crate::schedulers::SrsScheduler;
use crate::schedulers::effective_review_logs;
use crate::schedulers::get_scheduler_from_string;
use crate::schedulers::placement::place_due;
use crate::schedulers::read::Read;
use crate::schedulers::state_ids_sql;
use crate::schedulers::state_role;
use crate::schedulers::step_states;
use crate::schema::note::NotesSelector;
use crate::schema::note::UpdateNotesRequest;
use crate::schema::note::UpdateTags;
use crate::schema::review::CardBackRenderedPath;
use crate::schema::review::CliReviewInfo;
use crate::schema::review::GetReviewCardFilterRequest;
use crate::schema::review::GetReviewCardRequest;
use crate::schema::review::GetReviewCardResponse;
use crate::schema::review::RatingSubmission;
use crate::schema::review::ReviewLinkedNote;
use crate::schema::review::ReviewSnapshotRequest;
use crate::schema::review::ReviewSnapshotResponse;
use crate::schema::review::StateRole;
use crate::schema::review::StudyAction;
use crate::schema::review::SubmitStudyActionRequest;
use crate::schema::review::SubmitStudyActionResponse;
use crate::schema::review::UnmaskedImageOcclusion;
use crate::schema::review::UnmaskedImageOcclusionPart;
use crate::schema::review::UnmaskedImageOcclusionRequest;
use crate::schema::tag::CreateTagRequest;
use crate::search::evaluator::Evaluator;
/// Makes a path relative to the [files directory](get_files_dir), when it is inside it.
pub(crate) fn relative_to_files_dir(path: PathBuf) -> PathBuf {
    match path.strip_prefix(get_files_dir()) {
        Ok(relative) => relative.to_path_buf(),
        Err(_) => path,
    }
}

/// The HTML for web clients next to `rendered_path` (relative to the files directory when inside
/// it), in the same form, if there is HTML to show.
pub(crate) fn web_render_path(rendered_path: &Path) -> Option<PathBuf> {
    has_web_render_file(&resolve_in_files_dir(rendered_path))
        .then(|| web_render_filepath(rendered_path))
}

#[derive(Clone, Debug, FromRow)]
pub(crate) struct ReviewCard {
    pub(crate) note_id: NoteId,
    parser_name: String,
    pub(crate) card_order: u32,
    card_back_type: BackType,
    pub(crate) card_id: i64,
    pub(crate) card_state: StateId,
}

/// The columns of a [`ReviewCard`], for a query on `card c JOIN note n JOIN parser p`.
pub(crate) const REVIEW_CARD_COLUMNS: &str = r#"n.id as note_id,
            p.name as parser_name,
            c."order" as card_order,
            c.back_type as card_back_type,
            c.id as card_id,
            c.state as card_state"#;

/// Fetch the raw note text for a CLI card. Only called when the card's
/// `back_type` is [`BackType::Cli`]; non-CLI cards skip this query entirely.
async fn fetch_note_data_for_cli(db: &SqlitePool, note_id: NoteId) -> Result<String, Error> {
    sqlx::query_scalar(r"SELECT data FROM note WHERE id = ?")
        .bind(note_id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

#[derive(Clone, Debug, FromRow)]
struct LinkedNoteRow {
    searched_keyword: String,
    linked_note_id: NoteId,
    matched_keyword: Option<String>,
    parser_name: String,
    relation: crate::model::LinkRelation,
}

async fn get_linked_notes_for_review(
    db: &SqlitePool,
    note_id: NoteId,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Vec<ReviewLinkedNote>, Error> {
    let rows: Vec<LinkedNoteRow> = sqlx::query_as(
        r#"SELECT nl.searched_keyword, nl.linked_note_id, nl.matched_keyword, p.name as parser_name,
            nl.relation
          FROM note_link nl
          JOIN note n ON nl.linked_note_id = n.id
          JOIN parser p ON n.parser_id = p.id
          WHERE nl.parent_note_id = ?
          AND nl.linked_note_id IS NOT NULL
          ORDER BY nl."order""#,
    )
    .bind(note_id)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    let mut linked_notes = Vec::new();
    for row in rows {
        let parser = crate::parsers::find_parser_in_db(db, &row.parser_name, all_parsers).await?;
        let mut note_raw_path =
            get_output_raw_dir(parser.get_parser_name(), RenderOutputType::Note, None);
        note_raw_path.push(parser.get_output_filename(RenderOutputType::Note, row.linked_note_id));
        note_raw_path.set_extension(parser.file_extension());
        linked_notes.push(ReviewLinkedNote {
            searched_keyword: row.searched_keyword,
            note_id: row.linked_note_id,
            matched_keyword: row.matched_keyword,
            note_raw_path: relative_to_files_dir(note_raw_path),
            relation: row.relation,
        });
    }
    Ok(linked_notes)
}

#[expect(clippy::too_many_lines)]
#[expect(
    clippy::too_many_arguments,
    reason = "only called by `review_card_response`"
)]
fn build_review_card_response(
    ReviewCard {
        note_id,
        parser_name,
        card_order,
        card_back_type,
        card_id,
        card_state,
    }: ReviewCard,
    note_data: Option<String>,
    note_updated_at: DateTime<Utc>,
    cards_left_by_state: HashMap<StateId, u32>,
    time_estimate: Duration,
    parser: &dyn Parseable,
    linked_notes: Vec<ReviewLinkedNote>,
    keywords: Vec<String>,
    tags: Vec<String>,
) -> Result<GetReviewCardResponse, Error> {
    let mut card_front_rendered_path =
        parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
    card_front_rendered_path.push(parser.get_output_filename(
        RenderOutputType::Card(card_order as usize, CardSide::Front),
        note_id,
    ));
    let card_front_rendered_path = relative_to_files_dir(card_front_rendered_path);

    let mut card_front_raw_path = get_output_raw_dir(
        parser.get_parser_name(),
        RenderOutputType::Card(card_order as usize, CardSide::Front),
        None,
    );
    card_front_raw_path.push(parser.get_output_filename(
        RenderOutputType::Card(card_order as usize, CardSide::Front),
        note_id,
    ));
    card_front_raw_path.set_extension(parser.file_extension());
    let card_front_raw_path = relative_to_files_dir(card_front_raw_path);

    let mut note_raw_path =
        get_output_raw_dir(parser.get_parser_name(), RenderOutputType::Note, None);
    note_raw_path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
    note_raw_path.set_extension(parser.file_extension());
    let note_raw_path = relative_to_files_dir(note_raw_path);

    let card_back_rendered_path = match card_back_type {
        BackType::NoteFilePath | BackType::Cli => {
            let mut note_rendered_path =
                parser.get_output_rendered_dir(RenderOutputDirectoryType::Note);
            note_rendered_path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
            CardBackRenderedPath::Note(relative_to_files_dir(note_rendered_path))
        }
        BackType::CardFilePath => {
            let mut card_back_rendered_path =
                parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
            card_back_rendered_path.push(parser.get_output_filename(
                RenderOutputType::Card(card_order as usize, CardSide::Back),
                note_id,
            ));
            CardBackRenderedPath::CardBack(relative_to_files_dir(card_back_rendered_path))
        }
    };

    let card_back_raw_path = match card_back_type {
        BackType::NoteFilePath | BackType::Cli => {
            let mut path =
                get_output_raw_dir(parser.get_parser_name(), RenderOutputType::Note, None);
            path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
            path.set_extension(parser.file_extension());
            CardBackRenderedPath::Note(relative_to_files_dir(path))
        }
        BackType::CardFilePath => {
            let mut path = get_output_raw_dir(
                parser.get_parser_name(),
                RenderOutputType::Card(card_order as usize, CardSide::Back),
                None,
            );
            path.push(parser.get_output_filename(
                RenderOutputType::Card(card_order as usize, CardSide::Back),
                note_id,
            ));
            path.set_extension(parser.file_extension());
            CardBackRenderedPath::CardBack(relative_to_files_dir(path))
        }
    };

    // CLI cards: re-parse the note's `data` for `spares: cli start…end` blocks
    // and surface the block matching this card's `order` (1-based) so the
    // review loop can spawn `exec` and read a score from its stdout. Only
    // CLI cards have `BackType::Cli`; for everything else `cli` is `None`.
    let cli = if matches!(card_back_type, BackType::Cli) {
        let note_data = note_data.ok_or_else(|| {
            Error::Library(LibraryError::Card(crate::CardErrorKind::InvalidInput(
                format!(
                    "Note {} card {} is a CLI card (BackType::Cli) but note data was not loaded.",
                    note_id.letters(),
                    card_order
                ),
            )))
        })?;
        let cli_blocks = parse_cli_data(parser, &note_data)?;
        let cli_block = cli_blocks
            .get(
                card_order
                    .checked_sub(1)
                    .and_then(|i| usize::try_from(i).ok())
                    .unwrap_or(usize::MAX),
            )
            .map(|(cli_data, _range)| cli_data)
            .ok_or_else(|| {
                Error::Library(LibraryError::Card(crate::CardErrorKind::InvalidInput(
                    format!(
                        "Note {} card {} is a CLI card (BackType::Cli) but no \
                         matching `spares: cli start` block was found in note data.",
                        note_id.letters(),
                        card_order
                    ),
                )))
            })?;
        Some(CliReviewInfo {
            exec: cli_block.exec.clone(),
            surrounding: compute_surrounding_text(&note_data, &cli_blocks),
        })
    } else {
        None
    };

    // Both sides are shown in the same format, so HTML is used only if both sides have it.
    let web_paths = if parser.has_web_render() {
        let card_back_web_path = match &card_back_rendered_path {
            CardBackRenderedPath::CardBack(path) => {
                web_render_path(path).map(CardBackRenderedPath::CardBack)
            }
            CardBackRenderedPath::Note(path) => {
                web_render_path(path).map(CardBackRenderedPath::Note)
            }
        };
        web_render_path(&card_front_rendered_path).zip(card_back_web_path)
    } else {
        None
    };
    let (card_front_web_path, card_back_web_path) = web_paths.unzip();

    Ok(GetReviewCardResponse {
        note_id,
        card_order,
        card_id,
        card_state,
        card_flag: crate::model::CardFlag::None,
        card_front_rendered_path,
        card_back_rendered_path,
        card_front_web_path,
        card_back_web_path,
        card_front_raw_path,
        card_back_raw_path,
        note_raw_path,
        note_updated_at,
        parser_name,
        keywords,
        tags,
        card_tags: Vec::new(),
        read_only: false,
        cli,
        browser_sources: None,
        device_sources: None,
        typed_answer: None,
        audio: None,
        image_occlusions: None,
        cards_left_by_state,
        time_estimate,
        linked_notes,
    })
}

/// What is left of today's limits on `requested_date`'s local day. See
/// [`SparesExternalConfig::new_cards_daily_limit`] and
/// [`SparesExternalConfig::reviews_daily_limit`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DailyLimitsLeft {
    pub(crate) new: u32,
    pub(crate) reviews: u32,
    /// What is left of each [preset](crate::config::QueuePreset)'s own limits, by its index in
    /// [`QueueConfig::presets`](crate::config::QueueConfig::presets). Empty when no preset has
    /// limits.
    pub(crate) presets: Vec<PresetLimitsLeft>,
}

/// See [`DailyLimitsLeft`].
///
/// A preset's limits work like the top-level ones, on its own cards: with
/// `reviews_daily_limit = 100` on a preset whose 80 reviews are due, and
/// `new_cards_ignore_review_limit` off, at most 20 of its new cards are shown, whatever is left of
/// the top-level limits. The top-level new card limit only counts the reviews due that the
/// presets' review limits let through, so a preset holding back its reviews leaves room for new
/// cards elsewhere.
#[expect(clippy::too_many_lines)]
pub(crate) async fn daily_limits_left_with(
    db: &SqlitePool,
    config: &SparesExternalConfig,
    requested_date: DateTime<Utc>,
) -> Result<DailyLimitsLeft, Error> {
    ensure_note_positions_in(db, &config.queue).await?;
    resolve_preset_queries(db, config).await?;
    let (lower_limit, upper_limit) = get_start_end_local_date(&requested_date, config.zone());
    // The preset is only needed for the presets' own limits
    let preset = limited_preset_sql(&config.queue);
    // `LEFT JOIN`, so that the reviews of a deleted card still count, with no preset
    let studied: Vec<(Option<i64>, StateId, u32)> = sqlx::query_as(AssertSqlSafe(format!(
        r"SELECT {preset} AS preset, rl.previous_state, COUNT(DISTINCT rl.card_id)
        FROM review_log rl LEFT JOIN card c ON c.id = rl.card_id
        WHERE rl.reviewed_at >= ? AND rl.reviewed_at <= ? AND rl.kind = ?
        AND rl.previous_state IN ({})
        GROUP BY 1, 2",
        state_ids_sql(&[StateRole::New, StateRole::Review]),
    )))
    .bind(lower_limit.timestamp())
    .bind(upper_limit.timestamp())
    // Forgetting a card must not use up one of today's cards.
    .bind(ReviewLogKind::Review)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let studied_from = |role: StateRole, of_preset: Option<Option<usize>>| -> u32 {
        studied
            .iter()
            .filter(|(preset, studied_state, _)| {
                state_role(*studied_state) == Some(role)
                    && of_preset.is_none_or(|of_preset| preset_index(*preset) == of_preset)
            })
            .map(|(_, _, count)| count)
            .sum()
    };
    let new_studied = studied_from(StateRole::New, None);
    let reviews_studied = studied_from(StateRole::Review, None);
    let ignore_review_limit = config.new_cards_ignore_review_limit;

    let reviews_due: Vec<(Option<i64>, u32)> = if ignore_review_limit {
        Vec::new()
    } else {
        // Reviews that `reviews_after_linked_notes` holds back are not shown today, so they leave
        // their room to new cards. Any card holds them back here, not just those of the review's
        // query: the limits are the same whatever is reviewed, and a review is only held while a
        // card it links to relearns today, so the two rarely differ.
        let held_reviews_str = linked_notes_clause(&config.queue, upper_limit, None);
        sqlx::query_as(AssertSqlSafe(format!(
            r"SELECT {preset} AS preset, COUNT(*) FROM card c JOIN note n ON n.id = c.note_id
            WHERE c.state IN ({}) AND c.special_state IS NULL AND c.due <= ?{held_reviews_str}
            GROUP BY 1",
            state_ids_sql(&[StateRole::Review]),
        )))
        .bind(upper_limit.timestamp())
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?
    };
    let reviews_due_of = |of_preset: Option<usize>| -> u32 {
        reviews_due
            .iter()
            .filter(|(preset, _)| preset_index(*preset) == of_preset)
            .map(|(_, count)| count)
            .sum()
    };

    let has_preset_limits = config.queue.presets.values().any(QueuePreset::has_limits);
    let presets = if has_preset_limits {
        config
            .queue
            .presets
            .values()
            .enumerate()
            .map(|(index, preset)| {
                let new_studied = studied_from(StateRole::New, Some(Some(index)));
                let reviews_studied = studied_from(StateRole::Review, Some(Some(index)));
                let counted = if ignore_review_limit {
                    reviews_studied
                } else {
                    reviews_studied + new_studied
                };
                let reviews = preset
                    .reviews_daily_limit
                    .map(|limit| limit.saturating_sub(counted));
                let mut new = preset
                    .new_cards_daily_limit
                    .map(|limit| limit.saturating_sub(new_studied));
                if !ignore_review_limit && let Some(reviews) = reviews {
                    let room = reviews.saturating_sub(reviews_due_of(Some(index)));
                    new = Some(new.map_or(room, |new| new.min(room)));
                }
                PresetLimitsLeft { new, reviews }
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut new = config.new_cards_daily_limit.saturating_sub(new_studied);
    if ignore_review_limit {
        let reviews = config.reviews_daily_limit.saturating_sub(reviews_studied);
        return Ok(DailyLimitsLeft {
            new,
            reviews,
            presets,
        });
    }
    let reviews = config
        .reviews_daily_limit
        .saturating_sub(reviews_studied + new_studied);
    // New cards only fill the room the reviews due today leave under the review limit, counting
    // only the reviews the presets' own limits let through
    let reviews_due: u32 = reviews_due
        .iter()
        .map(|(preset, count)| {
            preset_index(*preset)
                .and_then(|index| presets.get(index))
                .and_then(|left| left.reviews)
                .map_or(*count, |left| (*count).min(left))
        })
        .sum();
    new = new.min(reviews.saturating_sub(reviews_due));
    Ok(DailyLimitsLeft {
        new,
        reviews,
        presets,
    })
}

/// The conditions that leave out new cards once today's new card limit is used up, and review
/// cards once the review limit is, each starting with `"\nAND "`. Empty while there is room.
///
/// Likewise for each preset's own limits, with `preset`, the SQL of a card's preset (see
/// [`limited_preset_sql`]): once the `languages` preset's new card limit is used up, its new cards
/// are left out, while other new cards are still shown.
pub(crate) fn daily_limits_clause(left: &DailyLimitsLeft, preset: &str) -> String {
    let mut clause = String::new();
    for (left, role) in [
        (left.new, StateRole::New),
        (left.reviews, StateRole::Review),
    ] {
        if left == 0 {
            let _ = write!(clause, "\nAND c.state NOT IN ({})", state_ids_sql(&[role]));
        }
    }
    for role in [StateRole::New, StateRole::Review] {
        let used_up = left
            .presets
            .iter()
            .positions(|left| left.of_role(role) == Some(0))
            .join(", ");
        if !used_up.is_empty() {
            // A card of no preset is `NULL`, which `IN` would make the whole condition
            let _ = write!(
                clause,
                "\nAND NOT (c.state IN ({}) AND COALESCE({preset}, -1) IN ({used_up}))",
                state_ids_sql(&[role])
            );
        }
    }
    clause
}

/// The cards an unfiltered review would show on `requested_date`, as a SQL condition with the due
/// limit inlined. Matches the default `where_clause` built in [`build_review_filter_query`], for
/// a review of `query`.
async fn review_eligibility_clause(
    db: &SqlitePool,
    query: &str,
    requested_date: DateTime<Utc>,
) -> Result<String, Error> {
    let config = read_external_config()?;
    let (_, card_due_limit) = get_start_end_local_date(&requested_date, config.zone());
    let not_new_card_str = daily_limits_clause(
        &daily_limits_left_with(db, &config, requested_date).await?,
        &limited_preset_sql(&config.queue),
    );
    let buried_state = SpecialState::BuriedUntilLaterToday as u8;
    let base_scope = format!(
        "((c.special_state IS NULL AND c.due <= {}{not_new_card_str}) OR (c.special_state = {buried_state}))",
        card_due_limit.timestamp()
    );
    // Only the due cards of the query hold others back, so scope the candidate search to today's
    // eligible cards before applying any query limits.
    let linked_notes_str =
        if !config.queue.new_after_linked_notes && !config.queue.reviews_after_linked_notes {
            String::new()
        } else {
            let card_ids = Evaluator::new(query)
                .with_scope(base_scope.clone())
                .get_card_ids(db)
                .await?;
            linked_notes_clause(
                &config.queue,
                card_due_limit,
                Some(&card_ids.into_iter().join(", ")),
            )
        };
    Ok(format!("{base_scope}{linked_notes_str}"))
}

/// Name of the filtered tag that holds the review snapshot for `query`. Whitespace outside quoted
/// strings is collapsed so trivially different spellings share a snapshot without colliding
/// queries whose quoted phrases differ in spacing.
fn review_snapshot_tag_name(query: &str) -> String {
    let mut normalized = String::with_capacity(query.len());
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let mut pending_space = false;
    for c in query.chars() {
        if let Some(open) = in_quote {
            normalized.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' || (open != '"' && matches!(c, '\u{201C}' | '\u{201D}')) {
                in_quote = None;
            }
        } else if c.is_whitespace() {
            if !normalized.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            if matches!(c, '"' | '\u{201C}' | '\u{201D}') {
                in_quote = Some(c);
            }
            normalized.push(c);
        }
    }
    let hash = blake3::hash(normalized.as_bytes()).to_hex();
    format!("review-{}", &hash[..8])
}

/// Whether `tag`, a review snapshot, was built on the day of `requested_date`, so review works
/// through it as it is rather than rebuilding it.
fn snapshot_built_today(tag: &Tag, requested_date: DateTime<Utc>, zone: Zone) -> bool {
    let (start_of_day, _) = get_start_end_local_date(&requested_date, zone);
    tag.updated_at >= start_of_day
}

/// The review snapshot of `query` built today by [`create_review_snapshot_tag`], if there is one.
pub(crate) async fn todays_review_snapshot(
    db: &SqlitePool,
    query: &str,
    requested_date: DateTime<Utc>,
    zone: Zone,
) -> Result<Option<TagId>, Error> {
    let tag: Option<Tag> = sqlx::query_as(r"SELECT * FROM tag WHERE name = ?")
        .bind(review_snapshot_tag_name(query))
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(tag
        .filter(|tag| snapshot_built_today(tag, requested_date, zone))
        .map(|tag| tag.id))
}

/// Resolves `query` against the cards due on `requested_date`, applying any per-group limits, and
/// stores the result in a filtered tag that review then works through with
/// [`GetReviewCardFilterRequest::FilteredTag`].
///
/// A query always maps to the same tag. The first call on a new local day rebuilds the tag's card
/// set; later calls that day return it unchanged, so a session can be resumed, and finishing it
/// doesn't make room for more cards.
pub async fn create_review_snapshot_tag(
    db: &SqlitePool,
    body: ReviewSnapshotRequest,
    requested_date: DateTime<Utc>,
) -> Result<ReviewSnapshotResponse, Error> {
    let ReviewSnapshotRequest { query } = body;
    let zone = read_external_config()?.zone();
    let tag_name = review_snapshot_tag_name(&query);
    let existing_tag: Option<Tag> = sqlx::query_as(r"SELECT * FROM tag WHERE name = ?")
        .bind(&tag_name)
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    let (tag_id, rebuilt) = match existing_tag {
        Some(tag) if snapshot_built_today(&tag, requested_date, zone) => (tag.id, false),
        Some(tag) => (tag.id, true),
        None => {
            // `auto_delete` stays off: if finishing the snapshot deleted the tag, running the
            // same query again that day would build a fresh set and exceed the limits.
            let tag = create_tag(
                db,
                CreateTagRequest {
                    name: tag_name.clone(),
                    description: format!("Review snapshot for `{query}`"),
                    query: Some(query.clone()),
                    auto_delete: false,
                    reschedule: true,
                },
                true,
            )
            .await?;
            (tag.id, true)
        }
    };

    if rebuilt {
        let scope = review_eligibility_clause(db, &query, requested_date).await?;
        let card_ids = Evaluator::new(&query)
            .with_scope(scope)
            .get_card_ids(db)
            .await?;
        // Leftovers from an earlier day are dropped along with their filtered-tag scheduler
        // data, as happens when a card finishes a filtered tag. They come back if still due.
        sqlx::query(
            r"UPDATE card SET custom_data = json_remove(custom_data, '$.' || json_quote(?))
            WHERE json_extract(custom_data, '$.' || json_quote(?)) IS NOT NULL",
        )
        .bind(tag_id.to_string())
        .bind(tag_id.to_string())
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
        sqlx::query(r"DELETE FROM card_tag WHERE tag_id = ?")
            .bind(tag_id)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let card_tag_entries = card_ids
            .into_iter()
            .map(|card_id| (card_id, tag_id))
            .collect::<Vec<_>>();
        create_card_tags(db, &card_tag_entries).await?;
        sqlx::query(r"UPDATE tag SET updated_at = ? WHERE id = ?")
            .bind(requested_date.timestamp())
            .bind(tag_id)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    }

    let card_count: u32 = sqlx::query_scalar(r"SELECT COUNT(*) FROM card_tag WHERE tag_id = ?")
        .bind(tag_id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(ReviewSnapshotResponse {
        tag_id,
        tag_name,
        rebuilt,
        card_count,
    })
}

pub(crate) struct ReviewFilterQuery {
    /// The cards to select from as `c`, with the `preset` column `where_clause`, `preset_sql` and
    /// [`queue_order_by`] refer to: [`cards_with_preset`].
    pub(crate) cards: String,
    /// Binds `card_due_limit` unless `is_filtered_tag`.
    pub(crate) where_clause: String,
    pub(crate) is_filtered_tag: bool,
    pub(crate) card_due_limit: DateTime<Utc>,
    /// The zone days are counted in. See [`Zone::from_config`].
    pub(crate) zone: Zone,
    /// See [`SparesExternalConfig::maximum_answer_time`].
    pub(crate) maximum_answer_seconds: Option<i64>,
    /// What is left of today's limits. Filtered tags have no limits.
    pub(crate) caps: QueueCaps,
    /// The SQL of a card's preset, for the presets' own limits in `caps`: `c.preset`, or `NULL`
    /// if no preset has limits of its own (see [`limited_preset_sql`]).
    pub(crate) preset_sql: String,
    /// The learning and relearning cards due later today that match the filter but are held back
    /// by [`QueueConfig::learn_ahead_limit`](crate::config::QueueConfig::learn_ahead_limit), as a
    /// SQL condition with nothing to bind. `None` for filtered tags, which hold nothing back.
    pub(crate) held_back_clause: Option<String>,
    /// The sort the query (or the filtered tag's query) asks for, for [`queue_order_by`].
    pub(crate) query_sort: Vec<String>,
    /// The cards of the filter, whether or not review would show them today, as a SQL condition
    /// over `c` with nothing to bind: those matching the query, those in the filtered tag, or
    /// `TRUE` for the default review.
    pub(crate) filter_cards_clause: String,
    /// The cards [`QueueConfig::new_after_linked_notes`] and
    /// [`QueueConfig::reviews_after_linked_notes`] hold back, as [`waiting_on_links`] gives them.
    /// `None` when both are off, and for filtered tags.
    ///
    /// [`QueueConfig::new_after_linked_notes`]: crate::config::QueueConfig::new_after_linked_notes
    /// [`QueueConfig::reviews_after_linked_notes`]: crate::config::QueueConfig::reviews_after_linked_notes
    pub(crate) waiting_clause: Option<String>,
}

/// Build the `where_clause`, `is_filtered_tag` flag, and `card_due_limit` for a review filter.
///
/// With `learn_ahead`, learning and relearning cards are only included once their step ends
/// within the learn ahead limit, as review shows them. Without it, they are included whenever
/// they are due, for clients that pick the time to show them themselves.
///
/// Returns `Ok(None)` when a `FilteredTag` filter references a tag that does not exist.
/// Returns `Err` when a `FilteredTag` filter references a tag that has no query.
/// Returns `Ok(Some(…))` on success.
pub(crate) async fn build_review_filter_query(
    db: &SqlitePool,
    config: &SparesExternalConfig,
    filter: Option<&GetReviewCardFilterRequest>,
    requested_date: DateTime<Utc>,
    learn_ahead: bool,
) -> Result<Option<ReviewFilterQuery>, Error> {
    ensure_note_positions_in(db, &config.queue).await?;
    resolve_preset_queries(db, config).await?;
    let (_, card_due_limit) = get_start_end_local_date(&requested_date, config.zone());
    let limits_left = daily_limits_left_with(db, config, requested_date).await?;
    let cards = cards_with_preset(&config.queue.presets);
    let preset_sql = if limited_preset_sql(&config.queue) == "NULL" {
        "NULL"
    } else {
        "c.preset"
    }
    .to_string();
    let not_new_card_str = daily_limits_clause(&limits_left, &preset_sql);
    let mut query_sort = Vec::new();
    let query_card_ids = if let Some(GetReviewCardFilterRequest::Query(query)) = filter {
        query_sort = Evaluator::new(query).card_order_by()?;
        let evaluator = Evaluator::new(query);
        Some(evaluator.get_card_ids(db).await?.into_iter().join(", "))
    } else {
        None
    };
    let card_id_query_str = query_card_ids
        .as_ref()
        .map(|ids| format!("\nAND c.id IN ({ids})"))
        .unwrap_or_default();
    let is_filtered_tag = matches!(filter, Some(GetReviewCardFilterRequest::FilteredTag { .. }));
    let mut filter_cards_clause = query_card_ids
        .as_ref()
        .map_or_else(|| "TRUE".to_string(), |ids| format!("c.id IN ({ids})"));
    let waiting_clause = (!is_filtered_tag)
        .then(|| waiting_on_links(&config.queue, card_due_limit, query_card_ids.as_deref()))
        .flatten();
    let buried_state = SpecialState::BuriedUntilLaterToday as u8;
    let learning_states = step_states().iter().join(", ");
    let learn_ahead_until = (requested_date + config.queue.learn_ahead_limit).timestamp();
    let where_clause = if let Some(GetReviewCardFilterRequest::FilteredTag { tag_id }) = filter {
        let tag_query_opt: Option<(Option<String>,)> =
            sqlx::query_as(r"SELECT query FROM tag WHERE id = ?")
                .bind(tag_id)
                .fetch_optional(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
        if tag_query_opt.is_none() {
            return Ok(None);
        }
        let Some((Some(tag_query),)) = tag_query_opt else {
            return Err(Error::Library(LibraryError::Tag(
                TagErrorKind::InvalidInput(
                    "Cannot study a tag that does not have a query.".to_string(),
                ),
            )));
        };
        query_sort = Evaluator::new(&tag_query).card_order_by()?;
        filter_cards_clause = format!(
            "c.id IN (SELECT ct.card_id FROM card_tag ct JOIN tag t ON ct.tag_id = t.id WHERE t.id = {tag_id})"
        );
        format!(
            "(c.special_state IS NULL OR c.special_state = {buried_state})\n    AND {filter_cards_clause}"
        )
    } else {
        let learn_ahead_str = if learn_ahead {
            format!(
                "\n    AND (c.state NOT IN ({learning_states}) OR c.due <= {learn_ahead_until})"
            )
        } else {
            String::new()
        };
        let linked_notes_str =
            linked_notes_clause(&config.queue, card_due_limit, query_card_ids.as_deref());
        format!(
            "((c.special_state IS NULL AND c.due <= ?{not_new_card_str})\n    OR (c.special_state = {buried_state})){card_id_query_str}{learn_ahead_str}{linked_notes_str}"
        )
    };
    let held_back_clause = (!is_filtered_tag).then(|| {
        format!(
            "c.special_state IS NULL AND c.state IN ({learning_states})\n    AND c.due > {learn_ahead_until} AND c.due <= {}{card_id_query_str}",
            card_due_limit.timestamp()
        )
    });
    let caps = if is_filtered_tag {
        QueueCaps::default()
    } else {
        QueueCaps::from_limits(&limits_left)
    };
    Ok(Some(ReviewFilterQuery {
        cards,
        where_clause,
        is_filtered_tag,
        card_due_limit,
        zone: config.zone(),
        maximum_answer_seconds: config.maximum_answer_seconds(),
        caps,
        preset_sql,
        held_back_clause,
        query_sort,
        filter_cards_clause,
        waiting_clause,
    }))
}

/// What is left of a review with `filter` today: how many cards in each state, and how long they
/// should take.
///
/// A card's time is that of a day of studying it in its state, by the [`StudyPace`] of the latest
/// such days of its preset: the time of a review, by how many times it is reviewed on such a day,
/// so a new card counts its learning steps too. The time of a review is the average of the card's
/// own reviews in the state it is in now, once it has [`MIN_CARD_REVIEWS`], since a card's first
/// sight as a new card can take minutes while its later reviews take seconds, or else that of
/// the pace. A card already reviewed today counts one more review, as it is through part of its
/// day. Each review counts for at most `filter.maximum_answer_seconds`, or [`MAX_REVIEW_SECONDS`]
/// when it is unset.
///
/// New and review cards are capped by `filter.caps`, what is left of today's limits, since the
/// queue shows no more than that. For example, with `reviews_daily_limit = 200`, 600 reviews due
/// after a holiday and 50 already done today, reviews show 150 rather than 550, so the count
/// reaches 0 when the day's reviews are done rather than looking endless. With
/// `new_cards_daily_limit = 20` and 5 new cards done, new shows 15 rather than every new card in
/// the collection. Learning and relearning cards are never held back, so they are never capped,
/// and filtered tags (whose caps are `None`) count every card in them.
///
/// The cards of a [preset](crate::config::QueuePreset) with limits of its own are capped by those
/// too, before the total is (see [`cap_counts`]). With 30 new `languages` cards and 10 left of
/// its limit, and 5 other new cards, new shows 15.
///
/// Learning and relearning cards due later today, held back by the learn ahead limit
/// (`filter.held_back_clause`), are not counted, as review does not show them yet, but their time
/// is, since they are still to be reviewed today.
///
/// The time estimate of a capped state is scaled down to the cards counted, by that state's
/// average time per card: 600 reviews taking 5 hours in all, capped to 150, take 1h15.
///
/// [`StudyPace`]: crate::api::study_pace::StudyPace
/// [`MAX_REVIEW_SECONDS`]: crate::api::study_pace::MAX_REVIEW_SECONDS
pub(crate) async fn get_cards_left_by_state_and_time_estimate(
    db: &SqlitePool,
    filter: &ReviewFilterQuery,
) -> Result<(HashMap<StateId, u32>, Duration), Error> {
    let rows = card_times(db, filter).await?;
    let needed = rows
        .iter()
        .map(|r| (preset_index(r.preset), r.state))
        .collect();
    let paces = StudyPaces::load(
        db,
        &filter.cards,
        filter.zone,
        filter.maximum_answer_seconds,
        &needed,
    )
    .await?;
    let mut counts = Vec::new();
    let mut held_back_seconds = 0.0;
    for row in rows {
        let preset = preset_index(row.preset);
        let pace = paces.of(preset, row.state);
        let reviews = if row.reviewed_today {
            1.0
        } else {
            pace.reviews_per_day
        };
        let seconds = (row.known_seconds
            + f64::from(row.count - row.known) * pace.seconds_per_review)
            * reviews;
        if row.held {
            held_back_seconds += seconds;
        } else {
            counts.push((row.state, preset, row.count, seconds));
        }
    }
    let counted = cap_counts(counts, &filter.caps);
    let total_time_seconds =
        counted.values().map(|(_, time)| time).sum::<f64>() + held_back_seconds;
    let cards_left_by_state = counted
        .into_iter()
        .map(|(state, (count, _))| (state, count))
        .collect();
    let time_estimate = Duration::seconds(total_time_seconds as i64);

    Ok((cards_left_by_state, time_estimate))
}

#[derive(FromRow)]
struct CardTimeRow {
    state: StateId,
    preset: Option<i64>,
    reviewed_today: bool,
    held: bool,
    count: u32,
    known: u32,
    known_seconds: f64,
}

/// Look up history only for eligible cards. Held cards contribute time but do not consume limits.
async fn card_times(
    db: &SqlitePool,
    filter: &ReviewFilterQuery,
) -> Result<Vec<CardTimeRow>, Error> {
    let (day_start, _) = get_start_end_local_date(&filter.card_due_limit, filter.zone);
    let candidates = |predicate: &str, held: bool| {
        format!(
            "SELECT c.id, c.state, c.preset, {held} AS held FROM {} c
         JOIN note n ON n.id = c.note_id JOIN parser p ON p.id = n.parser_id WHERE {predicate}",
            filter.cards
        )
    };
    let mut eligible = candidates(&filter.where_clause, false);
    if let Some(clause) = &filter.held_back_clause {
        eligible.push_str(" UNION ALL ");
        eligible.push_str(&candidates(clause, true));
    }
    let sql = format!(
        "WITH eligible AS ({eligible}), times AS MATERIALIZED (
            SELECT c.*, EXISTS(SELECT 1 FROM review_log t WHERE t.card_id=c.id AND t.kind={review}
                AND t.reviewed_at >= {day_start}) AS reviewed_today,
                (SELECT AVG({seconds}) FROM review_log rl WHERE rl.card_id=c.id
                 AND rl.kind={review} AND rl.previous_state=c.state HAVING COUNT(*) >= {MIN_CARD_REVIEWS}) AS seconds
            FROM eligible c)
         SELECT state, preset, held, reviewed_today, COUNT(*) AS count, COUNT(seconds) AS known,
             CAST(COALESCE(SUM(seconds),0) AS REAL) AS known_seconds
         FROM times GROUP BY state,preset,held,reviewed_today",
        review=ReviewLogKind::Review as u8, day_start=day_start.timestamp(),
        seconds=pace_answer_seconds("rl",filter.maximum_answer_seconds)
    );
    let mut query = sqlx::query_as(AssertSqlSafe(sql));
    if !filter.is_filtered_tag {
        query = query.bind(filter.card_due_limit.timestamp());
    }
    query
        .fetch_all(db)
        .await
        .map_err(|source| Error::Sqlx { source })
}

pub(crate) async fn unbury_cards_and_update_config(
    db: &SqlitePool,
    external: &SparesExternalConfig,
) -> Result<(), Error> {
    let mut config = read_internal_config(db).await?;
    let now = Utc::now();
    // Compare days of study, which start at `day_starts_at` in the configured zone, to determine
    // if cards should be unburied. This ensures that cards are unburied when a new day starts,
    // regardless of when reviews were performed (e.g., late at night vs. early morning).
    // For example, if a user reviews at 11 PM on day 1 and then at 6 AM on day 2, the cards
    // will be unburied on day 2 even though less than 24 hours have passed. A review at 1 AM
    // still belongs to day 1, so it does not unbury them.
    let zone = external.zone();
    let now_local_date = study_date(now, zone);
    // Handle the case where last_unburied might be MIN_UTC or out of range for local timezone
    // If it's MIN_UTC, treat it as never unburied, so we should always unbury
    let last_unburied_local_date = if config.last_unburied == DateTime::<Utc>::MIN_UTC {
        // Use a date far in the past that's safe for comparison
        // This ensures we always unbury on the first run
        NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()
    } else {
        study_date(config.last_unburied, zone)
    };
    if now_local_date > last_unburied_local_date {
        // Unbury
        unbury_cards_logged_as(db, None, now, Some(EventType::DailyUnbury)).await?;

        // Update config
        config.last_unburied = now;
        write_internal_config(db, &config).await?;
    }
    Ok(())
}

// Note that `requested_date` is not in `ReviewOptions` since we don't want the user to be able to edit it. However, for testing purposes, we still want to be able to mimic calling this function on different days, so it is included as an argument.
pub async fn get_review_card(
    db: &SqlitePool,
    body: GetReviewCardRequest,
    requested_date: DateTime<Utc>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Option<GetReviewCardResponse>, Error> {
    get_review_card_preferring(db, body, None, requested_date, all_parsers).await
}

/// [`get_review_card`], except that `preferred` is the card given if the review can still show it,
/// wherever it is in the order. A client that already shows the card it expects next, while a
/// rating is recorded, keeps it unless the rating took it out of the review (e.g. by burying it).
pub async fn get_review_card_preferring(
    db: &SqlitePool,
    body: GetReviewCardRequest,
    preferred: Option<CardId>,
    requested_date: DateTime<Utc>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Option<GetReviewCardResponse>, Error> {
    let GetReviewCardRequest { filter } = body;

    let config = read_external_config()?;
    // Unbury cards, if needed
    unbury_cards_and_update_config(db, &config).await?;

    // Build the filter query for matching cards
    let Some(review_filter) =
        build_review_filter_query(db, &config, filter.as_ref(), requested_date, true).await?
    else {
        return Ok(None);
    };
    let (cards_left_by_state, time_estimate) =
        get_cards_left_by_state_and_time_estimate(db, &review_filter).await?;
    let matching = matching_cards_sql(&review_filter);
    let ReviewFilterQuery {
        is_filtered_tag,
        card_due_limit,
        caps,
        query_sort,
        ..
    } = review_filter;

    let order_by = queue_order_by(
        &config,
        requested_date,
        &caps.showable(&cards_left_by_state),
        &query_sort,
    );
    let preferred_first = preferred
        .map(|id| format!("c.id = {id} DESC,\n    "))
        .unwrap_or_default();
    let query_str = formatdoc! {"
        {matching}
        SELECT {REVIEW_CARD_COLUMNS}
        FROM matching c
        JOIN note n ON c.note_id = n.id
        JOIN parser p ON n.parser_id = p.id
        ORDER BY
            {preferred_first}{order_by}
        LIMIT 1"
    };
    info!("{}", query_str);
    let mut query = sqlx::query_as(AssertSqlSafe(query_str));
    if !is_filtered_tag {
        query = query.bind(card_due_limit.timestamp());
    }
    let review_card_opt: Option<ReviewCard> = query
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    if let Some(review_card) = review_card_opt {
        let response = review_card_response(
            db,
            review_card,
            cards_left_by_state,
            time_estimate,
            all_parsers,
        )
        .await?;
        return Ok(Some(response));
    }
    Ok(None)
}

/// When review with `filter` can next show a card, once [`get_review_card`] has nothing to show
/// now: the time the earliest learning or relearning card held back by
/// [`QueueConfig::learn_ahead_limit`](crate::config::QueueConfig::learn_ahead_limit) comes within
/// it. `None` if no such card is due later today, so the review is done for the day.
pub async fn next_review_card_available_at(
    db: &SqlitePool,
    GetReviewCardRequest { filter }: GetReviewCardRequest,
    requested_date: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, Error> {
    let config = read_external_config()?;
    let Some(ReviewFilterQuery {
        held_back_clause: Some(held_back_clause),
        ..
    }) = build_review_filter_query(db, &config, filter.as_ref(), requested_date, true).await?
    else {
        return Ok(None);
    };
    let due: Option<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT MIN(c.due) FROM card c WHERE {held_back_clause}"
    )))
    .fetch_one(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let learn_ahead_limit = config.queue.learn_ahead_limit;
    Ok(due
        .and_then(|due| DateTime::from_timestamp(due, 0))
        .map(|due| (due - learn_ahead_limit).max(requested_date)))
}

/// Everything a client needs to show `review_card`.
pub(crate) async fn review_card_response(
    db: &SqlitePool,
    review_card: ReviewCard,
    cards_left_by_state: HashMap<StateId, u32>,
    time_estimate: Duration,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<GetReviewCardResponse, Error> {
    let note_data = if matches!(review_card.card_back_type, BackType::Cli) {
        Some(fetch_note_data_for_cli(db, review_card.note_id).await?)
    } else {
        None
    };
    let linked_notes = get_linked_notes_for_review(db, review_card.note_id, all_parsers).await?;
    let keywords: Vec<String> =
        sqlx::query_scalar(r"SELECT keyword FROM note_keyword WHERE note_id = ?")
            .bind(review_card.note_id)
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    let tags: Vec<String> = sqlx::query_scalar(
        r"SELECT t.name FROM tag t JOIN note_tag nt ON nt.tag_id = t.id
        WHERE nt.note_id = ? ORDER BY t.name",
    )
    .bind(review_card.note_id)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let note_updated_at: DateTime<Utc> =
        sqlx::query_scalar(r"SELECT updated_at FROM note WHERE id = ?")
            .bind(review_card.note_id)
            .fetch_one(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    let parser =
        crate::parsers::find_parser_in_db(db, review_card.parser_name.as_str(), all_parsers)
            .await?;
    let mut response = build_review_card_response(
        review_card,
        note_data,
        note_updated_at,
        cards_left_by_state,
        time_estimate,
        parser.as_ref(),
        linked_notes,
        keywords,
        tags,
    )?;
    add_card_extras(db, &mut response, all_parsers).await?;
    Ok(response)
}

/// Fills in the parts of `response` that come from parsing its card's note: the sources to compile
/// in the browser or to show on a device, the answers to type and the audio clips and text to play.
async fn add_card_extras(
    db: &SqlitePool,
    response: &mut GetReviewCardResponse,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<(), Error> {
    response.card_tags = crate::api::card_tags::card_tag_names(db, &[response.card_id])
        .await?
        .remove(&response.card_id)
        .unwrap_or_default();
    response.card_flag = sqlx::query_scalar("SELECT flag FROM card WHERE id = ?")
        .bind(response.card_id)
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?
        .unwrap_or(crate::model::CardFlag::None);
    let config = read_external_config()?;
    response.read_only = CardConfigs::load(db, &config, Some(&[response.card_id]))
        .await?
        .get(response.card_id)
        .read_schedule
        .is_some();
    let parser = crate::parsers::find_parser_in_db(db, &response.parser_name, all_parsers).await?;
    let loaded = load_review_card(db, parser.as_ref(), response).await;
    // Only cards compiled in the browser need their note parsed to be shown at all
    let (request, card) = match loaded {
        Ok(loaded) => loaded,
        Err(e) if !parser.renders_in_browser() => {
            warn!(
                "Note {} card {} could not be parsed for its typed answer and audio: {e}",
                response.note_id.letters(),
                response.card_order
            );
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    add_browser_render_sources(parser.as_ref(), response, &request, &card)?;
    add_device_sources(parser.as_ref(), response, &request, &card)?;
    response.typed_answer = typed_answer_info(parser.as_ref(), &card)?;
    let note_tts = TtsSetting::of_note(&request.custom_data);
    response.audio = card_audio(parser.as_ref(), &card, note_tts.as_ref());
    response.image_occlusions = masked_image_occlusions(response, &card);
    Ok(())
}

/// The image occlusions of `card`, `response`'s card, that its back still masks some of (see
/// [`masks_on_back`]), for the review page to show without masks. `None` if there are none, or if
/// the back is the note, which shows the original images.
fn masked_image_occlusions(
    response: &GetReviewCardResponse,
    card: &CardData,
) -> Option<Vec<UnmaskedImageOcclusion>> {
    if !matches!(
        response.card_back_rendered_path,
        CardBackRenderedPath::CardBack(_)
    ) {
        return None;
    }
    let masked: Vec<_> = card_image_occlusions(card)
        .enumerate()
        .filter(|(_, (cloze_indices, data))| {
            masks_on_back(cloze_indices, data, || cloze_count(&data.clozes_filepath))
        })
        .map(|(i, (_, data))| UnmaskedImageOcclusion {
            caption: image_occlusion_caption(data),
            order: i + 1,
        })
        .collect();
    (!masked.is_empty()).then_some(masked)
}

/// The image occlusions of `card`, in its order, with the clozes it asks for.
fn card_image_occlusions(
    card: &CardData,
) -> impl Iterator<Item = (&[(usize, ClozeHiddenReplacement)], &ImageOcclusionData)> {
    card.data.iter().filter_map(|part| match part {
        NotePart::ImageOcclusion {
            cloze_indices,
            data,
        } => Some((cloze_indices.as_slice(), data.as_ref())),
        _ => None,
    })
}

/// A part of the `order`th image occlusion (from 1) of card `card_order` of note `note_id`, without
/// masks, for the review page (see [`crate::parsers::image_occlusion::unmasked_overlay_svg`]).
///
/// A note's settings name its image occlusion's files by any path, so they are read only if they
/// are where the collection's renders may read (see [`readable_file`]).
pub async fn unmasked_image_occlusion(
    db: &SqlitePool,
    request: &UnmaskedImageOcclusionRequest,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<UnmaskedImageOcclusionFile, Error> {
    let &UnmaskedImageOcclusionRequest {
        note_id,
        card_order,
        order,
        part,
    } = request;
    let Some(note_data) = get_render_note_data(db, Some(vec![note_id]))
        .await?
        .into_iter()
        .next()
    else {
        return Ok(UnmaskedImageOcclusionFile::NotFound);
    };
    let parser = crate::parsers::find_parser_in_db(db, &note_data.parser_name, all_parsers).await?;
    let generate_request = render_note_data_to_generate_files_request::<
        std::collections::hash_map::RandomState,
    >(&note_data, None);
    let cards = get_cards(
        parser.as_ref(),
        None,
        &generate_request.note_data,
        false,
        false,
    )?;
    let data = (card_order as usize)
        .checked_sub(1)
        .and_then(|i| cards.get(i))
        .and_then(|card| {
            order
                .checked_sub(1)
                .and_then(|i| card_image_occlusions(card).nth(i))
        })
        .map(|(_, data)| data.clone());
    let Some(data) = data else {
        return Ok(UnmaskedImageOcclusionFile::NotFound);
    };
    let Some(original_image_filepath) = readable_file(&data.original_image_filepath) else {
        return Ok(UnmaskedImageOcclusionFile::NotFound);
    };
    let original_image = crate::platform::read(&original_image_filepath)
        .await
        .map_err(|e| Error::Io {
            description: format!("Failed to read {}", original_image_filepath.display()),
            source: e,
        })?;
    match part {
        UnmaskedImageOcclusionPart::Image => Ok(UnmaskedImageOcclusionFile::file(
            image::guess_format(&original_image)
                .map_or("application/octet-stream", |format| format.to_mime_type()),
            original_image,
        )),
        UnmaskedImageOcclusionPart::Markup => {
            let Some(clozes_filepath) = readable_file(&data.clozes_filepath) else {
                return Ok(UnmaskedImageOcclusionFile::NotFound);
            };
            let data = ImageOcclusionData {
                clozes_filepath,
                ..data
            };
            Ok(match unmasked_overlay_svg(&data, &original_image)? {
                Some(contents) => UnmaskedImageOcclusionFile::file("image/svg+xml", contents),
                None => UnmaskedImageOcclusionFile::NoMarkup,
            })
        }
    }
}

/// What [`unmasked_image_occlusion`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum UnmaskedImageOcclusionFile {
    File {
        contents: Vec<u8>,
        media_type: &'static str,
        /// Of `contents`, by blake3, for an `ETag`
        hash: String,
    },
    /// The image occlusion's Markup layer has no shapes
    NoMarkup,
    /// No such note, card or image occlusion, or its files aren't where renders may read
    NotFound,
}

impl UnmaskedImageOcclusionFile {
    fn file(media_type: &'static str, contents: Vec<u8>) -> Self {
        Self::File {
            hash: blake3::hash(&contents).to_hex().to_string(),
            contents,
            media_type,
        }
    }
}

/// `path`, without symbolic links, if it is a file in what a render of the collection may read
/// ([`crate::render::readable_dirs`]).
#[cfg(not(target_family = "wasm"))]
fn readable_file(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    let readable = crate::render::readable_dirs()
        .iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .any(|dir| path.starts_with(dir));
    (readable && path.is_file()).then_some(path)
}

/// `path`, if it has no `..`. A device has only its collection's files, and no links.
#[cfg(target_family = "wasm")]
fn readable_file(path: &Path) -> Option<PathBuf> {
    let inside = !path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir));
    inside.then(|| path.to_path_buf())
}

pub async fn get_review_card_by_id(
    db: &SqlitePool,
    card_id: CardId,
    filter: Option<&GetReviewCardFilterRequest>,
    requested_date: DateTime<Utc>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Option<GetReviewCardResponse>, Error> {
    let review_card_opt: Option<ReviewCard> = sqlx::query_as(
        r#"SELECT
            n.id as note_id,
            p.name as parser_name,
            c."order" as card_order,
            c.back_type as card_back_type,
            c.id as card_id,
            c.state as card_state
        FROM card c
        JOIN note n ON c.note_id = n.id
        JOIN parser p ON n.parser_id = p.id
        WHERE c.id = ?"#,
    )
    .bind(card_id)
    .fetch_optional(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    match review_card_opt {
        Some(review_card) => {
            // Compute cards_left_by_state and time_estimate using the same filter as the review session
            let (cards_left_by_state, time_estimate) = match build_review_filter_query(
                db,
                &read_external_config()?,
                filter,
                requested_date,
                true,
            )
            .await?
            {
                Some(review_filter) => {
                    get_cards_left_by_state_and_time_estimate(db, &review_filter).await?
                }
                // Tag not found — no cards left to review under this filter
                None => (HashMap::new(), Duration::zero()),
            };

            let response = review_card_response(
                db,
                review_card,
                cards_left_by_state,
                time_estimate,
                all_parsers,
            )
            .await?;
            Ok(Some(response))
        }
        None => Ok(None),
    }
}

/// Updates the card's scheduler data for `filtered_tag`, returning whether this review finished the
/// card's run through the tag. The caller then removes the card from the tag, once the review that
/// references the tag has been written.
pub fn update_filtered_tag_scheduler_data(
    scheduler: &dyn SrsScheduler,
    filtered_tag: &Tag,
    updated_card: &mut Card,
    rating: RatingId,
    recall_duration: Duration,
    reviewed_at: DateTime<Utc>,
) -> Result<bool, Error> {
    let scheduler_name = scheduler.get_scheduler_name();
    let tag_id_str = filtered_tag.id.to_string();
    assert!(matches!(updated_card.custom_data, Value::Object(_)));
    let custom_data = updated_card.custom_data.as_object().unwrap();
    let filtered_tag_scheduler_data = custom_data
        .get(&tag_id_str)
        .and_then(|x| x.get(scheduler_name));
    let new_filtered_tag_scheduler_data_opt = scheduler.filtered_tag_schedule(
        filtered_tag_scheduler_data,
        updated_card,
        rating,
        reviewed_at,
        recall_duration,
    )?;
    let custom_data = updated_card.custom_data.as_object_mut().unwrap();
    if let Some(new_filtered_tag_scheduler_data) = new_filtered_tag_scheduler_data_opt {
        custom_data
            .entry(tag_id_str)
            .and_modify(|v| {
                if let Some(tag_object) = v.as_object_mut() {
                    tag_object.insert(
                        scheduler_name.to_string(),
                        new_filtered_tag_scheduler_data.clone(),
                    );
                }
            })
            .or_insert_with(|| {
                Value::Object(serde_json::Map::from_iter([(
                    scheduler_name.to_string(),
                    new_filtered_tag_scheduler_data,
                )]))
            });
    } else {
        // Delete scheduler data for the filtered tag
        if let Some(tag_object) = custom_data
            .get_mut(&tag_id_str)
            .and_then(|v| v.as_object_mut())
        {
            tag_object.remove(scheduler_name);
            if tag_object.is_empty() {
                custom_data.remove(&tag_id_str);
            }
        }
        return Ok(true);
    }
    Ok(false)
}

pub async fn rate_card(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    submission: RatingSubmission,
    reviewed_at: DateTime<Utc>,
    log: bool,
) -> Result<Option<i64>, Error> {
    let config = read_external_config()?;
    // Boxed, since the config makes a large future for every caller to carry
    Box::pin(rate_card_with_config(
        db,
        scheduler,
        &config,
        submission,
        reviewed_at,
        log,
    ))
    .await
}

/// [`rate_card`] with `config` rather than the settings'.
pub(crate) async fn rate_card_with_config(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    config: &SparesExternalConfig,
    submission: RatingSubmission,
    reviewed_at: DateTime<Utc>,
    log: bool,
) -> Result<Option<i64>, Error> {
    let mut tx = begin_study_action(db).await?;
    let (event_id, after) = Box::pin(rate_card_on(
        &mut tx,
        scheduler,
        config,
        submission,
        reviewed_at,
        log,
    ))
    .await?;
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    after.run(db).await;
    Ok(event_id)
}

/// Starts the transaction of a study action. It takes the write lock up front (`IMMEDIATE`), so
/// that two actions on the same card, or two attempts at the same
/// [`action_id`](SubmitStudyActionRequest::action_id), run one after the other: the later one
/// reads what the earlier one committed, rather than both reading the card as it was and the
/// later one failing, or overwriting the earlier one, when it writes.
async fn begin_study_action(db: &SqlitePool) -> Result<sqlx::Transaction<'_, Sqlite>, Error> {
    db.begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

/// What a study action leaves to do once its transaction has committed: changes that reach past
/// the collection's tables, so can't be rolled back with it.
///
/// They don't make the action fail: by the time they run, the action has committed, and a client
/// told it failed would try it again. A failure is logged instead.
#[derive(Default)]
#[must_use]
pub(crate) struct AfterCommit {
    /// A note to give the leech tag, as [`tag_leech`] does: tagging a note writes its files.
    leech: Option<LeechTagging>,
    /// Notes whose files the notes repository has to catch up with, after buried cards were
    /// tagged
    reconcile: Vec<NoteId>,
}

struct LeechTagging {
    leech: LeechConfig,
    note_id: NoteId,
    at: DateTime<Utc>,
    log: bool,
    /// The rating's event, whose group the tag joins
    group_with: Option<i64>,
}

impl AfterCommit {
    pub(crate) async fn run(self, db: &SqlitePool) {
        if let Some(tagging) = self.leech {
            // Boxed, since updating a note makes a large future for every caller to carry
            let tagged = Box::pin(tag_leech(
                db,
                &tagging.leech,
                tagging.note_id,
                tagging.at,
                tagging.log,
                tagging.group_with,
            ))
            .await;
            if let Err(e) = tagged {
                log::error!(
                    "Failed to tag note {} as a leech after rating its card: {e}",
                    tagging.note_id
                );
            }
        }
        notes_vcs::reconcile_after(db, self.reconcile, "tag buried cards").await;
    }
}

/// The scheduler that rates a card whose settings are `config`, when the session rates with
/// `session`: `read` for a [read-only](crate::config::QueuePreset::read_only) card, whatever the
/// session uses, else the session's. A session can't rate other cards with `read`.
fn rating_scheduler<'a>(
    session: &'a dyn SrsScheduler,
    read: &'a Read,
    config: &SparesExternalConfig,
) -> Result<&'a dyn SrsScheduler, Error> {
    if config.read_schedule.is_some() {
        return Ok(read);
    }
    if !session.rates_sessions() {
        return Err(Error::Library(LibraryError::Scheduler(
            SchedulerErrorKind::InvalidInput(format!(
                "the `{}` scheduler only rates the cards of read-only presets",
                session.get_scheduler_name()
            )),
        )));
    }
    Ok(session)
}

/// [`rate_card_with_config`] in the caller's transaction, which has to commit before the returned
/// [`AfterCommit`] runs.
#[expect(clippy::too_many_lines)]
async fn rate_card_on(
    db: &mut SqliteConnection,
    scheduler: &dyn SrsScheduler,
    config: &SparesExternalConfig,
    RatingSubmission {
        card_id,
        rating,
        recall_duration,
        rate_duration,
        tag_id,
    }: RatingSubmission,
    reviewed_at: DateTime<Utc>,
    log: bool,
) -> Result<(Option<i64>, AfterCommit), Error> {
    let (recall_duration, rate_duration) = config.cap_answer_time(recall_duration, rate_duration);
    // Validate input
    let filtered_tag_opt = if let Some(tag_id) = tag_id {
        let tag: Tag = sqlx::query_as(r"SELECT * FROM tag WHERE id = ?")
            .bind(tag_id)
            .fetch_one(&mut *db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        if tag.query.is_none() {
            return Err(Error::Library(LibraryError::Tag(
                TagErrorKind::InvalidInput("Supplied tag id is not a filtered tag.".to_string()),
            )));
        }
        Some(tag)
    } else {
        None
    };

    let before_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&mut *db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    // With the steps and sibling burying of the card's preset
    // Boxed, since every caller of rating carries its future
    let configs = Box::pin(CardConfigs::load(&mut *db, config, Some(&[card_id]))).await?;
    let config = configs.get(card_id);
    let read = Read;
    let scheduler = rating_scheduler(scheduler, &read, config)?;
    if let Some(filtered_tag) = &filtered_tag_opt
        && !filtered_tag.reschedule
    {
        let event_id = rate_card_without_rescheduling(
            db,
            scheduler,
            filtered_tag,
            before_card,
            rating,
            recall_duration,
            rate_duration,
            reviewed_at,
            log,
        )
        .await?;
        return Ok((event_id, AfterCommit::default()));
    }
    let mut card = before_card.clone();

    // Get review logs for this card
    let mut review_logs = fetch_review_logs_for_replay(&mut *db, card_id).await?;
    // A card the other scheduler last rated, like a read-only card rated with FSRS again, takes
    // up from this scheduler's own reviews of it, if any. Not for a card that becomes read-only:
    // `read` keeps no memory, and replaying would make a card in review look new, so its first
    // Seen would be logged as a new card's and use up one of today's new cards.
    if scheduler.measures_recall()
        && !scheduler
            .get_states()
            .iter()
            .any(|state| state.id == card.state)
    {
        let replayed =
            scheduler.compute_memory_state(config, review_logs.clone(), card.desired_retention)?;
        card.stability = replayed.stability;
        card.stability_fast = replayed.stability_fast;
        card.difficulty = replayed.difficulty;
        card.state = replayed.state;
    }

    // Schedule card.
    // After a forget the newest row is the marker, and reviews before it were explicitly
    // discarded. Handing either to the scheduler would make this review look like a continuation
    // of a lapse rather than the first review of a reset card.
    let (mut updated_card, mut new_review_log) = scheduler.schedule(
        config,
        &card,
        effective_review_logs(&review_logs),
        rating,
        reviewed_at,
        recall_duration,
        rate_duration,
    )?;
    // Validate scheduler's output
    assert!(matches!(updated_card.custom_data, Value::Object(_)));
    assert!(matches!(new_review_log.custom_data, Value::Object(_)));

    // Place the card among the due dates the scheduler allows.
    review_logs.push(new_review_log.clone());
    updated_card.due = place_due(
        &mut *db,
        scheduler,
        config,
        &updated_card,
        &review_logs,
        reviewed_at,
    )
    .await?;
    // A goal's card is not left to be due after the goal's day with too little recall on it.
    updated_card.due =
        keep_due_for_goals(&mut *db, config, scheduler, &updated_card, reviewed_at).await?;
    // Record the interval the card was actually given, not the one the scheduler proposed before
    // placement moved it. Postponing reads this back to measure how overdue a card is.
    new_review_log.scheduled_time = Some((updated_card.due - reviewed_at).num_seconds());

    // Update filtered tag scheduler data
    let finished_tag = match &filtered_tag_opt {
        Some(filtered_tag) => update_filtered_tag_scheduler_data(
            scheduler,
            filtered_tag,
            &mut updated_card,
            rating,
            recall_duration,
            reviewed_at,
        )?
        .then_some(filtered_tag),
        None => None,
    };

    // Rating the card is what its buries since are counted until
    reset_bury_count(&mut updated_card.custom_data);

    // Add entry to review_log
    let lapses_before = scheduler.lapses(&mut *db, card_id).await?;
    let review_log_id = insert_review_on(&mut *db, &new_review_log, tag_id).await?;
    let lapses = scheduler.lapses(&mut *db, card_id).await?;
    let leech = lapses > lapses_before && config.leech.acts_on(lapses);

    // Update card with all new properties from updated_card
    // special_state is set to None to clear any burial state (e.g. BuriedUntilLaterToday), unless
    // the card became a leech to suspend.
    let special_state =
        (leech && config.leech.action == LeechAction::Suspend).then_some(SpecialState::Suspended);
    let _update_card_result = sqlx::query(
        r"UPDATE card SET due = ?, stability = ?, stability_fast = ?, difficulty = ?, special_state = ?, state = ?, updated_at = ?, custom_data = ? WHERE id = ?",
    )
    .bind(updated_card.due.timestamp())
    .bind(updated_card.stability)
    .bind(updated_card.stability_fast)
    .bind(updated_card.difficulty)
    .bind(special_state)
    .bind(updated_card.state)
    .bind(updated_card.updated_at.timestamp())
    .bind(updated_card.custom_data.clone())
    .bind(card.id)
    .execute(&mut *db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    // Siblings are buried until the day is over, so a review of an earlier day, sent late by an
    // offline client, would bury them a day too long.
    let reviewed_today =
        study_date(reviewed_at, config.zone()) >= study_date(Utc::now(), config.zone());
    let buried_siblings = if filtered_tag_opt.is_none() && reviewed_today {
        bury_siblings(&mut *db, config, &before_card, reviewed_at).await?
    } else {
        Vec::new()
    };

    // Remove the card from the filtered tag it finished. This waits until the review is written,
    // since deleting an emptied tag first would leave the review referencing a missing tag.
    let left_tag = match finished_tag {
        Some(filtered_tag) => Some(finish_filtered_tag(&mut *db, card_id, filtered_tag).await?),
        None => None,
    };

    let mut event_id = None;
    if log {
        let payload = RateCardPayload {
            review_log_id,
            card: UpdateCardPayload {
                card_id,
                order: None,
                back_type: None,
                due: Some(Transition {
                    before: before_card.due,
                    after: updated_card.due,
                }),
                stability: Some(Transition {
                    before: before_card.stability,
                    after: updated_card.stability,
                }),
                stability_fast: Some(Transition {
                    before: before_card.stability_fast,
                    after: updated_card.stability_fast,
                }),
                difficulty: Some(Transition {
                    before: before_card.difficulty,
                    after: updated_card.difficulty,
                }),
                desired_retention: None,
                special_state: (before_card.special_state != special_state).then_some(Transition {
                    before: before_card.special_state,
                    after: special_state,
                }),
                state: Some(Transition {
                    before: before_card.state,
                    after: updated_card.state,
                }),
                flag: None,
                custom_data: (updated_card.custom_data != before_card.custom_data).then_some(
                    Transition {
                        before: before_card.custom_data,
                        after: updated_card.custom_data,
                    },
                ),
            },
            left_tag,
            buried_siblings,
        };
        let event_ids = insert_events_on(
            db,
            &[(EventType::RateCard, to_value(&payload).unwrap())],
            reviewed_at,
            None,
        )
        .await?;
        event_id = Some(*event_ids.first().unwrap());
    }
    let after = AfterCommit {
        leech: leech.then(|| LeechTagging {
            leech: config.leech.clone(),
            note_id: before_card.note_id,
            at: reviewed_at,
            log,
            group_with: event_id,
        }),
        reconcile: Vec::new(),
    };
    Ok((event_id, after))
}

/// Rates `before_card` while studying `filtered_tag`, a tag that does not reschedule
/// ([`Tag::reschedule`]): only the card's progress through the tag changes, and the rating is
/// logged as a [`ReviewLogKind::Cram`].
///
/// The cram row is what makes the rating count in statistics and the review heatmap. Every replay
/// of the card's history (rating, `spares card reschedule`, the optimizer, sync) skips it, so the
/// card keeps its memory state and due date, as if the rating had never happened. The undo event
/// records the row in [`RateCardPayload::review_log_id`], so undo deletes it.
///
/// For example, rating a card Good in an `exam-cram` tag while its next review is in 10 days
/// leaves it due in 10 days, writes a cram with rating Good, `previous_state` the card's state
/// and no `scheduled_time`, and moves the card one Good closer to leaving the tag.
#[expect(clippy::too_many_arguments)]
async fn rate_card_without_rescheduling(
    db: &mut SqliteConnection,
    scheduler: &dyn SrsScheduler,
    filtered_tag: &Tag,
    before_card: Card,
    rating: RatingId,
    recall_duration: Duration,
    rate_duration: Duration,
    reviewed_at: DateTime<Utc>,
    log: bool,
) -> Result<Option<i64>, Error> {
    let mut updated_card = before_card.clone();
    let finished = update_filtered_tag_scheduler_data(
        scheduler,
        filtered_tag,
        &mut updated_card,
        rating,
        recall_duration,
        reviewed_at,
    )?;
    // A cram is a rating too, which its buries since are counted until
    reset_bury_count(&mut updated_card.custom_data);
    // Clears any burial, as rating a card always does
    sqlx::query(
        r"UPDATE card SET special_state = NULL, updated_at = ?, custom_data = ? WHERE id = ?",
    )
    .bind(reviewed_at.timestamp())
    .bind(updated_card.custom_data.clone())
    .bind(before_card.id)
    .execute(&mut *db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let cram = ReviewLog {
        card_id: Some(before_card.id),
        reviewed_at,
        kind: ReviewLogKind::Cram,
        rating: Some(rating),
        scheduler_name: scheduler.get_scheduler_name().to_string(),
        scheduled_time: None,
        recall_duration: Some(recall_duration.num_seconds()),
        rate_duration: Some(rate_duration.num_seconds()),
        previous_state: before_card.state,
        ..ReviewLog::new()
    };
    let review_log_id = insert_review_on(&mut *db, &cram, Some(filtered_tag.id)).await?;
    // Written after the cram, since deleting an emptied tag first would leave the cram
    // referencing a missing tag.
    let left_tag = if finished {
        Some(finish_filtered_tag(&mut *db, before_card.id, filtered_tag).await?)
    } else {
        None
    };
    if !log {
        return Ok(None);
    }
    let payload = RateCardPayload {
        review_log_id,
        card: UpdateCardPayload {
            card_id: before_card.id,
            order: None,
            back_type: None,
            due: None,
            stability: None,
            stability_fast: None,
            difficulty: None,
            desired_retention: None,
            special_state: before_card.special_state.map(|state| Transition {
                before: Some(state),
                after: None,
            }),
            state: None,
            flag: None,
            custom_data: (updated_card.custom_data != before_card.custom_data).then_some(
                Transition {
                    before: before_card.custom_data,
                    after: updated_card.custom_data,
                },
            ),
        },
        left_tag,
        buried_siblings: Vec::new(),
    };
    let event_ids = insert_events_on(
        db,
        &[(EventType::RateCard, to_value(&payload).unwrap())],
        reviewed_at,
        None,
    )
    .await?;
    Ok(Some(*event_ids.first().unwrap()))
}

/// Adds [`LeechConfig::tag_name`] to the note of a card that just became a leech, recording an
/// undo event if `log`. With `group_with`, the event that made it one (the rating), the tag's
/// events join that event's group, so undoing it untags the note too.
pub(crate) async fn tag_leech(
    db: &SqlitePool,
    leech: &LeechConfig,
    note_id: NoteId,
    at: DateTime<Utc>,
    log: bool,
    group_with: Option<i64>,
) -> Result<(), Error> {
    let response = update_notes(
        db,
        UpdateNotesRequest {
            selector: NotesSelector::Ids(vec![note_id]),
            parser_id: None,
            data: None,
            keywords: None,
            tags: UpdateTags::ModifyTags {
                tags_to_remove: None,
                tags_to_add: Some(vec![leech.tag_name.clone()]),
            },
            custom_data: None,
        },
        at,
        &get_all_parsers(),
        log,
    )
    .await?;
    if let (Some(leader), Some(tag_event)) = (group_with, response.event_id) {
        join_event_group(db, leader, tag_event).await?;
    }
    Ok(())
}

/// Whether later notes with new cards link to note `note_id`, so that
/// [`QueueConfig::new_after_linked_notes`](crate::config::QueueConfig::new_after_linked_notes)
/// holds them back while it has new cards, for
/// [`BuryNewSiblings::UnlessBlocking`]. Always `false` with that setting off.
async fn holds_back_new_cards(
    db: &mut SqliteConnection,
    config: &SparesExternalConfig,
    note_id: NoteId,
) -> Result<bool, Error> {
    if !config.queue.new_after_linked_notes {
        return Ok(false);
    }
    ensure_note_positions(&mut *db, &config.queue).await?;
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM note_prerequisite nl \
         JOIN note_position lp ON lp.note_id = nl.prerequisite_id \
         JOIN note_position pp ON pp.note_id = nl.note_id \
         JOIN card pc ON pc.note_id = nl.note_id \
         WHERE nl.prerequisite_id = ? AND nl.score <= ? \
         AND lp.position < pp.position \
         AND pc.state IN ({}) \
         AND (pc.special_state IS NULL OR pc.special_state IN ({}, {})))",
        state_ids_sql(&[StateRole::New]),
        SpecialState::SchedulerBuried as u8,
        SpecialState::BuriedUntilLaterToday as u8,
    )))
    .bind(note_id)
    .bind(config.queue.linked_note_max_score)
    .fetch_one(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })
}

/// Buries the siblings of `card` (the other cards of its note) that
/// [`QueueConfig::bury_new_siblings`](crate::config::QueueConfig::bury_new_siblings) and
/// [`QueueConfig::bury_review_siblings`](crate::config::QueueConfig::bury_review_siblings) say
/// to, now that it was rated at `reviewed_at`. Returns their changes, for the rating's undo event.
async fn bury_siblings(
    db: &mut SqliteConnection,
    config: &SparesExternalConfig,
    card: &Card,
    reviewed_at: DateTime<Utc>,
) -> Result<Vec<UpdateCardPayload>, Error> {
    let queue = &config.queue;
    let bury_new = match queue.bury_new_siblings {
        BuryNewSiblings::No => false,
        BuryNewSiblings::Yes => true,
        BuryNewSiblings::UnlessBlocking => {
            !holds_back_new_cards(&mut *db, config, card.note_id).await?
        }
    };
    let roles = [
        (bury_new, StateRole::New),
        (queue.bury_review_siblings, StateRole::Review),
    ]
    .into_iter()
    .filter_map(|(bury, role)| bury.then_some(role))
    .collect::<Vec<_>>();
    let states = state_ids_sql(&roles);
    if states.is_empty() {
        return Ok(Vec::new());
    }
    let (_, end_of_day) = get_start_end_local_date(&reviewed_at, config.zone());
    let sibling_ids: Vec<CardId> = sqlx::query_scalar(AssertSqlSafe(format!(
        r"UPDATE card SET special_state = ?, updated_at = ?
        WHERE note_id = ? AND id != ? AND special_state IS NULL AND due <= ? AND state IN ({states})
        RETURNING id"
    )))
    .bind(SpecialState::SchedulerBuried)
    .bind(reviewed_at.timestamp())
    .bind(card.note_id)
    .bind(card.id)
    .bind(end_of_day.timestamp())
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(sibling_ids
        .into_iter()
        .map(|card_id| UpdateCardPayload {
            card_id,
            order: None,
            back_type: None,
            due: None,
            stability: None,
            stability_fast: None,
            difficulty: None,
            desired_retention: None,
            special_state: Some(Transition {
                before: None,
                after: Some(SpecialState::SchedulerBuried),
            }),
            state: None,
            flag: None,
            custom_data: None,
        })
        .collect())
}

/// Removes the card from a filtered tag it finished, deleting the tag if `auto_delete` is set and
/// the card was its last. Returns the tag if it was deleted.
pub(crate) async fn leave_filtered_tag(
    db: &SqlitePool,
    card_id: CardId,
    tag_id: TagId,
    auto_delete: bool,
) -> Result<Option<DeletedTag>, Error> {
    let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
    let deleted = leave_filtered_tag_on(&mut tx, card_id, tag_id, auto_delete).await?;
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    Ok(deleted)
}

/// [`leave_filtered_tag`] in the caller's transaction
async fn leave_filtered_tag_on(
    db: &mut SqliteConnection,
    card_id: CardId,
    tag_id: TagId,
    auto_delete: bool,
) -> Result<Option<DeletedTag>, Error> {
    sqlx::query(r"DELETE FROM card_tag WHERE card_id = ? AND tag_id = ?")
        .bind(card_id)
        .bind(tag_id)
        .execute(&mut *db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    if !auto_delete {
        return Ok(None);
    }
    Ok(delete_empty_tags_on(db, &[tag_id]).await?.pop())
}

/// [`leave_filtered_tag`] for a rating, recording how the card left `tag` for its undo
async fn finish_filtered_tag(
    db: &mut SqliteConnection,
    card_id: CardId,
    tag: &Tag,
) -> Result<FilteredTagExit, Error> {
    let deleted = leave_filtered_tag_on(db, card_id, tag.id, tag.auto_delete).await?;
    Ok(FilteredTagExit {
        tag_id: tag.id,
        deleted_tag: deleted.as_ref().map(|d| d.tag.clone()),
        review_log_ids: deleted.map(|d| d.review_log_ids).unwrap_or_default(),
    })
}

/// Reverses [`leave_filtered_tag`] for an undone review, recreating the tag if it was deleted.
pub(crate) async fn rejoin_filtered_tag(
    db: &SqlitePool,
    card_id: CardId,
    left_tag: &FilteredTagExit,
) -> Result<(), Error> {
    if let Some(tag) = &left_tag.deleted_tag {
        // The tag is restored as it was, without rerunning its query, which today could match
        // cards that were never in it.
        sqlx::query(
            r"INSERT OR IGNORE INTO tag (id, name, description, query, auto_delete, reschedule, created_at, updated_at, usn)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, -1)",
        )
        .bind(tag.id)
        .bind(&tag.name)
        .bind(&tag.description)
        .bind(&tag.query)
        .bind(tag.auto_delete)
        .bind(tag.reschedule)
        .bind(tag.created_at.timestamp())
        .bind(tag.updated_at.timestamp())
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    }
    restore_review_tags(db, left_tag.tag_id, &left_tag.review_log_ids).await?;
    // Skipped if the tag has since been deleted some other way.
    sqlx::query(
        r"INSERT OR IGNORE INTO card_tag (card_id, tag_id) SELECT ?, id FROM tag WHERE id = ?",
    )
    .bind(card_id)
    .bind(left_tag.tag_id)
    .execute(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(())
}

/// Adds `review_log` to the review log: a review produced by [`SrsScheduler::schedule`], or a
/// cram built by [`rate_card_without_rescheduling`]. Its `id` and `tag_id` are ignored.
pub(crate) async fn insert_review(
    db: &SqlitePool,
    review_log: &ReviewLog,
    tag_id: Option<TagId>,
) -> Result<i64, Error> {
    let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
    insert_review_on(&mut conn, review_log, tag_id).await
}

/// [`insert_review`] on the caller's connection, such as inside its transaction
pub(crate) async fn insert_review_on(
    db: &mut SqliteConnection,
    review_log: &ReviewLog,
    tag_id: Option<TagId>,
) -> Result<i64, Error> {
    let id = next_id(&mut *db, IdTable::ReviewLog).await?;
    sqlx::query_scalar(r"INSERT INTO review_log (id, card_id, reviewed_at, kind, rating, scheduler_name, scheduled_time, recall_duration, rate_duration, previous_state, tag_id, custom_data, usn) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, -1) RETURNING id")
        .bind(id)
        .bind(review_log.card_id)
        .bind(review_log.reviewed_at.timestamp())
        .bind(review_log.kind)
        .bind(review_log.rating)
        .bind(&review_log.scheduler_name)
        .bind(review_log.scheduled_time)
        .bind(review_log.recall_duration)
        .bind(review_log.rate_duration)
        .bind(review_log.previous_state)
        // Records which filtered tag the card was answered under, if any. The scheduler has
        // no notion of tags, so this is stamped here rather than in `schedule`.
        .bind(tag_id)
        .bind(&review_log.custom_data)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

pub async fn bury_card(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    card_id: CardId,
    at: DateTime<Utc>,
    log: bool,
) -> Result<Option<i64>, Error> {
    let mut tx = begin_study_action(db).await?;
    let (event_id, after) = bury_card_on(&mut tx, scheduler, card_id, at, log).await?;
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    after.run(db).await;
    Ok(event_id)
}

/// [`bury_card`] in the caller's transaction, which has to commit before the returned
/// [`AfterCommit`] runs.
async fn bury_card_on(
    db: &mut SqliteConnection,
    scheduler: &dyn SrsScheduler,
    card_id: CardId,
    at: DateTime<Utc>,
    log: bool,
) -> Result<(Option<i64>, AfterCommit), Error> {
    let before_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&mut *db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    validate_bury_target(before_card.special_state)?;

    let mut buried_card = scheduler.bury(&before_card)?;
    let config = read_external_config()?;
    let tag_as_buried = buried_card.special_state == Some(SpecialState::UserBuried)
        && count_bury(&mut buried_card.custom_data, at, &config);

    // Update card with all new properties from buried_card
    let _update_card_result = sqlx::query(
        r"UPDATE card SET due = ?, stability = ?, stability_fast = ?, difficulty = ?, special_state = ?, state = ?, custom_data = ?, updated_at = ? WHERE id = ?",
    )
    .bind(buried_card.due.timestamp())
    .bind(buried_card.stability)
    .bind(buried_card.stability_fast)
    .bind(buried_card.difficulty)
    .bind(buried_card.special_state)
    .bind(buried_card.state)
    .bind(&buried_card.custom_data)
    .bind(at.timestamp())
    .bind(card_id)
    .execute(&mut *db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    let mut event_id = None;
    if log {
        let payload = vec![UpdateCardPayload {
            card_id,
            order: None,
            back_type: None,
            due: (buried_card.due != before_card.due).then_some(Transition {
                before: before_card.due,
                after: buried_card.due,
            }),
            stability: ((buried_card.stability - before_card.stability).abs() > ALLOWED_F64_ERROR)
                .then_some(Transition {
                    before: before_card.stability,
                    after: buried_card.stability,
                }),
            stability_fast: ((buried_card.stability_fast - before_card.stability_fast).abs()
                > ALLOWED_F64_ERROR)
                .then_some(Transition {
                    before: before_card.stability_fast,
                    after: buried_card.stability_fast,
                }),
            difficulty: ((buried_card.difficulty - before_card.difficulty).abs()
                > ALLOWED_F64_ERROR)
                .then_some(Transition {
                    before: before_card.difficulty,
                    after: buried_card.difficulty,
                }),
            desired_retention: None,
            special_state: Some(Transition {
                before: before_card.special_state,
                after: buried_card.special_state,
            }),
            state: (buried_card.state != before_card.state).then_some(Transition {
                before: before_card.state,
                after: buried_card.state,
            }),
            flag: None,
            custom_data: (buried_card.custom_data != before_card.custom_data).then_some(
                Transition {
                    before: before_card.custom_data,
                    after: buried_card.custom_data,
                },
            ),
        }];
        let event_ids = insert_events_on(
            &mut *db,
            &[(EventType::BuryCards, to_value(&payload).unwrap())],
            at,
            None,
        )
        .await?;
        event_id = Some(*event_ids.first().unwrap());
    }
    let mut after = AfterCommit::default();
    if tag_as_buried {
        // Boxed, as tagging makes a large future for every caller to carry
        let (group, note_ids) = Box::pin(tag_buried_cards_on(
            db,
            &[card_id],
            &config,
            at,
            log,
            event_id,
        ))
        .await?;
        event_id = group;
        after.reconcile = note_ids;
    }
    Ok((event_id, after))
}

/// The longest [`action_id`](SubmitStudyActionRequest::action_id) a client may give
pub const MAX_ACTION_ID_LEN: usize = 128;

/// A new [`action_id`](SubmitStudyActionRequest::action_id): 32 random hex digits
pub fn new_action_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

/// How long the [`action_id`](SubmitStudyActionRequest::action_id)s of study actions are kept:
/// a retry after that is carried out again.
const ACTION_ID_DAYS: i64 = 30;

/// Carries out a study action, and returns its undo event.
///
/// A rating or bury is written in one transaction: the card's new scheduling state, its review
/// log row, its progress through a filtered tag (and leaving it), the siblings it buries, the tag
/// for buried cards, the undo event, and the record of its
/// [`action_id`](SubmitStudyActionRequest::action_id). Either all of it is written or, if any
/// write fails, none of it. Only tagging a leech's note and updating the notes repository happen
/// after the transaction commits (see [`AfterCommit`]).
///
/// A rating or bury without an `action_id` is refused. With an `action_id` this collection has
/// carried out before, nothing is written and the first
/// attempt's response is returned, so that a client can send an action again when it doesn't know
/// whether it went through (its response was lost, say). The same id with a different request is
/// refused with [`LibraryError::StudyActionConflict`].
// Note that `reviewed_at` is not present in the request body since we don't want the user to be able to edit it. However, for testing purposes, we still want to be able to mimic calling this function on different days, so it is included as an argument.
pub async fn submit_study_action(
    db: &SqlitePool,
    body: SubmitStudyActionRequest,
    at: DateTime<Utc>,
) -> Result<SubmitStudyActionResponse, Error> {
    let SubmitStudyActionRequest {
        scheduler_name,
        action,
        action_id,
    } = body;

    let scheduler = get_scheduler_from_string(scheduler_name.as_str())?;

    match action {
        StudyAction::Rate(_) | StudyAction::Bury { .. } => {
            let Some(action_id) = action_id else {
                return Err(Error::Library(LibraryError::InvalidStudyAction(
                    "Rating and burying a card take an action_id".to_string(),
                )));
            };
            return Box::pin(submit_card_action(
                db,
                scheduler.as_ref(),
                &scheduler_name,
                action,
                &action_id,
                at,
            ))
            .await;
        }
        StudyAction::Advance { .. } | StudyAction::Postpone { .. } if action_id.is_some() => {
            Err(Error::Library(LibraryError::InvalidStudyAction(
                "Advancing and postponing cards don't take an action_id".to_string(),
            )))
        }
        StudyAction::Advance { count, query } => {
            let config = read_external_config()?;
            let move_cards_result = scheduler.advance(db, &config, count, query, at).await?;
            let event_id = if move_cards_result.card_payloads.is_empty() {
                None
            } else {
                insert_events(
                    db,
                    &[(
                        EventType::AdvanceCards,
                        to_value(&move_cards_result.card_payloads).unwrap(),
                    )],
                    at,
                    None,
                )
                .await?
                .first()
                .copied()
            };
            Ok(SubmitStudyActionResponse { event_id })
        }
        StudyAction::Postpone { count, query } => {
            let config = read_external_config()?;
            let move_cards_result = scheduler.postpone(db, &config, count, query, at).await?;
            let event_id = if move_cards_result.card_payloads.is_empty() {
                None
            } else {
                insert_events(
                    db,
                    &[(
                        EventType::PostponeCards,
                        to_value(&move_cards_result.card_payloads).unwrap(),
                    )],
                    at,
                    None,
                )
                .await?
                .first()
                .copied()
            };
            Ok(SubmitStudyActionResponse { event_id })
        }
    }
}

/// A rating or bury, carried out at most once per `action_id` (see [`submit_study_action`])
async fn submit_card_action(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    scheduler_name: &str,
    action: StudyAction,
    action_id: &str,
    at: DateTime<Utc>,
) -> Result<SubmitStudyActionResponse, Error> {
    validate_action_id(action_id)?;
    // What a retry has to repeat exactly: everything the client sent but the id
    let request = serde_json::json!({ "scheduler_name": scheduler_name, "action": &action });
    let request = serde_json::to_string(&request).expect("serializable");
    let config = match &action {
        StudyAction::Rate(_) => Some(read_external_config()?),
        _ => None,
    };
    let mut tx = begin_study_action(db).await?;
    if let Some(response) = recorded_study_action(&mut tx, action_id, &request).await? {
        return Ok(response);
    }
    let (event_id, after) = match (action, &config) {
        (StudyAction::Rate(submission), Some(config)) => {
            rate_card_on(&mut tx, scheduler, config, submission, at, true).await?
        }
        (StudyAction::Bury { card_id }, _) => {
            bury_card_on(&mut tx, scheduler, card_id, at, true).await?
        }
        _ => unreachable!("only ratings and buries are submitted here"),
    };
    let response = SubmitStudyActionResponse { event_id };
    record_study_action(&mut tx, action_id, &request, &response, at).await?;
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    after.run(db).await;
    Ok(response)
}

/// Refuses an [`action_id`](SubmitStudyActionRequest::action_id) that is empty, longer than
/// [`MAX_ACTION_ID_LEN`], or has characters other than printable ASCII.
fn validate_action_id(id: &str) -> Result<(), Error> {
    if id.is_empty() || id.len() > MAX_ACTION_ID_LEN || !id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::Library(LibraryError::InvalidStudyAction(format!(
            "An action_id has 1 to {MAX_ACTION_ID_LEN} printable ASCII characters, without spaces"
        ))));
    }
    Ok(())
}

/// The response of the study action `id`, if it was carried out: `request` has to be what it was
/// then.
async fn recorded_study_action(
    db: &mut SqliteConnection,
    id: &str,
    request: &str,
) -> Result<Option<SubmitStudyActionResponse>, Error> {
    let row: Option<(String, String)> =
        sqlx::query_as(r"SELECT request, response FROM study_action WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    let Some((recorded, response)) = row else {
        return Ok(None);
    };
    if recorded != request {
        return Err(Error::Library(LibraryError::StudyActionConflict(format!(
            "The action_id {id} was used for a different study action"
        ))));
    }
    serde_json::from_str(&response).map(Some).map_err(|e| {
        Error::Library(LibraryError::InvalidStudyAction(format!(
            "The recorded response of study action {id} can't be read: {e}"
        )))
    })
}

/// Records that the study action `id` was carried out with `response`, and forgets the ones older
/// than [`ACTION_ID_DAYS`].
async fn record_study_action(
    db: &mut SqliteConnection,
    id: &str,
    request: &str,
    response: &SubmitStudyActionResponse,
    at: DateTime<Utc>,
) -> Result<(), Error> {
    sqlx::query(r"DELETE FROM study_action WHERE created_at < ?")
        .bind((at - Duration::days(ACTION_ID_DAYS)).timestamp())
        .execute(&mut *db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    sqlx::query(
        r"INSERT INTO study_action (id, request, response, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(id)
    .bind(request)
    .bind(serde_json::to_string(response).expect("serializable"))
    .bind(at.timestamp())
    .execute(&mut *db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(())
}

/// The cards moved without a review since their last replayed row: their latest
/// [`ReviewLogKind::Reschedule`] row (a due date set by hand, a postponement, an advance or a
/// break) is newer than their latest review or forget. Rescheduling keeps their due date, unless
/// [`reschedule_moved_cards`](crate::config::SparesExternalConfig::reschedule_moved_cards) is
/// set.
///
/// With `card_ids`, only those cards are looked at.
pub(crate) async fn pinned_card_ids(
    db: &SqlitePool,
    card_ids: Option<&[CardId]>,
) -> Result<HashSet<CardId>, Error> {
    let ids = card_ids.map(|ids| format!("[{}]", ids.iter().join(",")));
    // Rows are ordered as replay orders them, so a review and a move in the same second are
    // told apart by which was written last.
    let pinned: Vec<CardId> = sqlx::query_scalar(
        r"SELECT card_id FROM (
            SELECT card_id, kind, ROW_NUMBER() OVER (
                PARTITION BY card_id ORDER BY reviewed_at DESC, id DESC
            ) AS latest
            FROM review_log
            WHERE card_id IS NOT NULL
              AND (kind < ?1 OR kind = ?2)
              AND (?3 IS NULL OR card_id IN (SELECT value FROM json_each(?3)))
          )
          WHERE latest = 1 AND kind = ?2",
    )
    .bind(ReviewLogKind::FIRST_UNREPLAYED)
    .bind(ReviewLogKind::Reschedule)
    .bind(ids)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(pinned.into_iter().collect())
}

/// The cards a reschedule with `config` keeps where they are: the [`pinned_card_ids`], unless
/// [`reschedule_moved_cards`](crate::config::SparesExternalConfig::reschedule_moved_cards) is
/// set.
pub(crate) async fn cards_kept_by_reschedule(
    db: &SqlitePool,
    config: &SparesExternalConfig,
    card_ids: Option<&[CardId]>,
) -> Result<HashSet<CardId>, Error> {
    if config.reschedule_moved_cards {
        Ok(HashSet::new())
    } else {
        pinned_card_ids(db, card_ids).await
    }
}

/// Recomputes every card's memory state from its review log and gives it a new due date, with
/// the steps of each card's [preset](crate::config::QueuePreset). Cards moved since their last
/// review keep their due date (see [`cards_kept_by_reschedule`]).
///
/// Logs the cards it changed as an [`EventType::RescheduleCards`] event, and returns its id (none
/// if no card changed). Undoing it by id restores those cards, not the scheduler settings that
/// called for the reschedule.
pub(crate) async fn reschedule_all_cards(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    config: &SparesExternalConfig,
    at: DateTime<Utc>,
) -> Result<Option<i64>, Error> {
    let changes = reschedule_all_cards_unlogged(db, scheduler, config, at).await?;
    if changes.is_empty() {
        return Ok(None);
    }
    let event_ids = insert_events(
        db,
        &[(EventType::RescheduleCards, to_value(&changes).unwrap())],
        at,
        None,
    )
    .await?;
    Ok(event_ids.first().copied())
}

/// [`reschedule_all_cards`] without logging it, returning the cards it changed for an event of
/// the caller's, such as optimizing's.
pub(crate) async fn reschedule_all_cards_unlogged(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    config: &SparesExternalConfig,
    at: DateTime<Utc>,
) -> Result<Vec<UpdateCardPayload>, Error> {
    // Suspended and buried cards are included: they keep their special state, but should come
    // back with a memory state and due date that match their history.
    let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card")
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    // Get all review logs for cards. Every card is a candidate here, so this fetches the whole
    // table rather than building an `IN` list. Orphaned rows (deleted cards) are excluded up front
    // rather than in Rust: there is nothing to reschedule for them, and on a long-lived database
    // they only grow in number. Forget markers are kept for the cards that remain:
    // `compute_memory_state` needs them to know where to restart replay. Crams are left out, like
    // `fetch_review_logs_for_replay` does, so placement does not measure intervals from them.
    let all_review_logs: Vec<ReviewLog> = sqlx::query_as(
        r"SELECT * FROM review_log WHERE card_id IS NOT NULL AND kind < ?
          ORDER BY card_id, reviewed_at ASC, id ASC",
    )
    .bind(ReviewLogKind::FIRST_UNREPLAYED)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let grouped_review_logs = all_review_logs
        .into_iter()
        .filter_map(|rl| rl.card_id.map(|card_id| (card_id, rl)))
        .into_group_map();
    let configs = CardConfigs::load(db, config, None).await?;
    let before = cards.clone();
    let cards_with_review_logs = cards
        .into_iter()
        .map(|card| {
            let review_logs = grouped_review_logs
                .get(&card.id)
                .cloned()
                .unwrap_or_default();
            (card, review_logs)
        })
        .collect::<Vec<_>>();
    let pinned = cards_kept_by_reschedule(db, config, None).await?;
    scheduler
        .reschedule(db, &configs, cards_with_review_logs, &pinned, at)
        .await?;

    let after: HashMap<CardId, Card> = sqlx::query_as::<_, Card>(r"SELECT * FROM card")
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?
        .into_iter()
        .map(|card| (card.id, card))
        .collect();
    let changes: Vec<UpdateCardPayload> = before
        .iter()
        .filter_map(|old| {
            let new = after.get(&old.id)?;
            Some(build_update_card_payload(old.id, old, new)).filter(UpdateCardPayload::has_changes)
        })
        .collect();
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::image_occlusion::list_note_image_occlusions;
    use crate::api::note::tests::tests::create_note_helper;
    use crate::api::note::update_notes;
    use crate::api::statistics::get_statistics;
    use crate::api::tag::create_tag;
    use crate::model::Card;
    use crate::model::NEW_CARD_STATE;
    use crate::model::TagId;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::NoteResponse;
    use crate::schema::note::NotesSelector;
    use crate::schema::note::UpdateNotesRequest;
    use crate::schema::note::UpdateTags;
    use crate::schema::review::StatisticsRequest;

    #[test]
    fn paths_relative_to_files_dir_resolve_back() {
        let inside = get_files_dir().join("markdown").join("0001.md");
        let relative = relative_to_files_dir(inside.clone());
        assert_eq!(relative, PathBuf::from("markdown/0001.md"));
        assert_eq!(crate::config::resolve_in_files_dir(&relative), inside);

        let outside = PathBuf::from("/elsewhere/0001.md");
        assert_eq!(relative_to_files_dir(outside.clone()), outside);
        assert_eq!(crate::config::resolve_in_files_dir(&outside), outside);
    }

    async fn create_note(pool: &sqlx::SqlitePool) -> (NoteResponse, Vec<Card>) {
        // Create note
        let created_notes = create_note_helper(pool).await;
        let last_note = created_notes.last().unwrap();

        // Get card_id for note
        let cards_res: Result<Vec<Card>, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM card WHERE note_id = ? ORDER BY due")
                .bind(last_note.id)
                .fetch_all(pool)
                .await;
        assert!(cards_res.is_ok());
        let cards = cards_res.unwrap();
        assert!(!cards.is_empty());

        (last_note.clone(), cards)
    }

    /// The note's keywords and tags come with the card, for clients to show beside it.
    #[sqlx::test]
    async fn test_review_card_keywords_and_tags(pool: SqlitePool) -> () {
        use crate::api::note::create_notes;
        use crate::api::parser::tests::create_parser_helper;
        use crate::schema::note::CreateNoteRequest;
        use crate::schema::note::CreateNotesRequest;

        let parser = create_parser_helper(&pool, "markdown").await;
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![CreateNoteRequest {
                data: "The capital of France is {{Paris}}.".to_string(),
                keywords: vec!["France".to_string()],
                tags: vec!["geography".to_string(), "europe".to_string()],
                is_suspended: false,
                custom_data: serde_json::Map::new(),
            }],
        };
        let now = Utc::now();
        create_notes(&pool, request, now, &get_all_parsers(), false)
            .await
            .unwrap();
        let card_id: CardId = sqlx::query_scalar(r"SELECT id FROM card")
            .fetch_one(&pool)
            .await
            .unwrap();
        let review_card = get_review_card_by_id(&pool, card_id, None, now, &get_all_parsers())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(review_card.keywords, ["France"]);
        assert_eq!(review_card.tags, ["europe", "geography"]);
    }

    #[sqlx::test]
    async fn test_review_card_typed_answer(pool: SqlitePool) -> () {
        use crate::api::note::create_notes;
        use crate::api::parser::tests::create_parser_helper;
        use crate::parsers::TypeAnswer;
        use crate::parsers::typed_answer::TypedAnswerInfo;
        use crate::parsers::typed_answer::TypedBlank;
        use crate::schema::note::CreateNoteRequest;
        use crate::schema::note::CreateNotesRequest;

        let parser = create_parser_helper(&pool, "markdown").await;
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![CreateNoteRequest {
                data: "The capital of France is {{[t:ci;h:city] *Paris*}}. {{Not typed}}"
                    .to_string(),
                keywords: Vec::new(),
                tags: Vec::new(),
                is_suspended: false,
                custom_data: serde_json::Map::new(),
            }],
        };
        let now = Utc::now();
        create_notes(&pool, request, now, &get_all_parsers(), false)
            .await
            .unwrap();
        let card_ids: Vec<CardId> = sqlx::query_scalar(r"SELECT id FROM card ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let mut typed_answers = Vec::new();
        for card_id in card_ids {
            let review_card = get_review_card_by_id(&pool, card_id, None, now, &get_all_parsers())
                .await
                .unwrap()
                .unwrap();
            typed_answers.push((review_card.card_order, review_card.typed_answer));
        }
        typed_answers.sort_by_key(|(order, _)| *order);
        assert_eq!(
            typed_answers,
            vec![
                (
                    1,
                    Some(TypedAnswerInfo {
                        mode: TypeAnswer::Diff {
                            ignore_case: true,
                            ignore_combining: false,
                        },
                        blanks: vec![TypedBlank {
                            expected: "Paris".to_string(),
                            hint: Some("city".to_string()),
                            also_accepted: Vec::new(),
                        }],
                    })
                ),
                (2, None),
            ]
        );
    }

    #[sqlx::test]
    async fn test_review_card_audio(pool: SqlitePool) -> () {
        use crate::api::note::create_notes;
        use crate::api::parser::tests::create_parser_helper;
        use crate::parsers::audio::AudioItem;
        use crate::parsers::audio::CardAudio;
        use crate::parsers::audio::Speech;
        use crate::parsers::tts::TtsVoice;
        use crate::schema::note::CreateNoteRequest;
        use crate::schema::note::CreateNotesRequest;

        let speech = |text: &str| {
            AudioItem::Speech(Speech {
                text: text.to_string(),
                voice: TtsVoice {
                    lang: Some("en_US".to_string()),
                    ..TtsVoice::default()
                },
            })
        };
        let parser = create_parser_helper(&pool, "markdown").await;
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![CreateNoteRequest {
                data: "[🔊](/m/q.mp3) Translate: {{ [🔊](/m/a.mp3) good morning}}".to_string(),
                keywords: Vec::new(),
                tags: Vec::new(),
                is_suspended: false,
                // The note setting `tts`, as importing stores it
                custom_data: serde_json::json!({"tts": "en_US"})
                    .as_object()
                    .unwrap()
                    .clone(),
            }],
        };
        let now = Utc::now();
        create_notes(&pool, request, now, &get_all_parsers(), false)
            .await
            .unwrap();
        let card_id: CardId = sqlx::query_scalar(r"SELECT id FROM card")
            .fetch_one(&pool)
            .await
            .unwrap();
        let review_card = get_review_card_by_id(&pool, card_id, None, now, &get_all_parsers())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            review_card.audio,
            Some(CardAudio {
                front: vec![
                    AudioItem::Clip("/m/q.mp3".to_string()),
                    speech("Translate:"),
                ],
                back: vec![
                    AudioItem::Clip("/m/a.mp3".to_string()),
                    speech("good morning"),
                ],
            })
        );
    }

    /// A Markdown note of `parser_id` with an image occlusion of two clozes and a markup circle,
    /// with `edit` applied to its snippet, and the original image's contents.
    async fn create_image_occlusion_note(
        pool: &SqlitePool,
        parser_id: i64,
        name: &str,
        edit: impl FnOnce(String) -> String,
    ) -> (NoteId, Vec<u8>) {
        use crate::api::image_occlusion::create_image_occlusion;
        use crate::api::note::create_notes;
        use crate::schema::note::CreateNoteRequest;
        use crate::schema::note::CreateNotesRequest;

        let mut image = Vec::new();
        image::RgbaImage::new(40, 30)
            .write_to(
                &mut std::io::Cursor::new(&mut image),
                image::ImageFormat::Png,
            )
            .unwrap();
        let clozes = r##"<svg width="40" height="30" xmlns="http://www.w3.org/2000/svg"><g class="layer" id="markup-group"><title>Markup</title><circle id="svg_9" cx="20" cy="15" r="3" fill="red"/></g><g class="layer" id="clozes-group"><title>Clozes</title><rect id="svg_1" x="1" y="1" width="5" height="5" fill="#FFEBA2"/><rect id="svg_2" x="20" y="20" width="5" height="5" fill="#FFEBA2"/></g></svg>"##;
        let created = create_image_occlusion(
            pool,
            parser_id,
            &image,
            &format!("{name}.png"),
            clozes,
            &get_all_parsers(),
        )
        .await
        .unwrap();
        let request = CreateNotesRequest {
            parser_id,
            requests: vec![CreateNoteRequest {
                data: format!("{name}\n\n{}", edit(created.snippet)),
                keywords: Vec::new(),
                tags: Vec::new(),
                is_suspended: false,
                custom_data: serde_json::Map::new(),
            }],
        };
        let notes = create_notes(pool, request, Utc::now(), &get_all_parsers(), false)
            .await
            .unwrap();
        (notes.notes[0].id, image)
    }

    /// The `image_occlusions` of the review cards of `note_id`, by card order.
    async fn review_image_occlusions(
        pool: &SqlitePool,
        note_id: NoteId,
    ) -> Vec<Option<Vec<UnmaskedImageOcclusion>>> {
        let card_ids: Vec<CardId> =
            sqlx::query_scalar(r#"SELECT id FROM card WHERE note_id = ? ORDER BY "order""#)
                .bind(note_id)
                .fetch_all(pool)
                .await
                .unwrap();
        let mut image_occlusions = Vec::new();
        for card_id in card_ids {
            let review_card =
                get_review_card_by_id(pool, card_id, None, Utc::now(), &get_all_parsers())
                    .await
                    .unwrap()
                    .unwrap();
            image_occlusions.push(review_card.image_occlusions);
        }
        image_occlusions
    }

    #[sqlx::test]
    async fn test_review_card_unmasked_image_occlusions(pool: SqlitePool) -> () {
        use crate::api::parser::tests::create_parser_helper;

        let parser = create_parser_helper(&pool, "markdown").await;
        // By default the back emphasizes its answer and masks the other cloze
        let (note_id, image) =
            create_image_occlusion_note(&pool, parser.id, "unmask-default", |s| s).await;
        let data = &list_note_image_occlusions(&pool, note_id, &get_all_parsers())
            .await
            .unwrap()[0];
        let masked = Some(vec![UnmaskedImageOcclusion {
            caption: image_occlusion_caption(data),
            order: 1,
        }]);
        assert!(
            masked.as_ref().unwrap()[0]
                .caption
                .starts_with("Unmask Default")
        );
        assert_eq!(
            review_image_occlusions(&pool, note_id).await,
            vec![masked.clone(), masked]
        );

        let unmasked = |card_order, order, part| {
            let pool = pool.clone();
            async move {
                let request = UnmaskedImageOcclusionRequest {
                    note_id,
                    card_order,
                    order,
                    part,
                };
                unmasked_image_occlusion(&pool, &request, &get_all_parsers())
                    .await
                    .unwrap()
            }
        };
        assert_eq!(
            unmasked(2, 1, UnmaskedImageOcclusionPart::Image).await,
            UnmaskedImageOcclusionFile::file("image/png", image)
        );
        let UnmaskedImageOcclusionFile::File {
            contents,
            media_type,
            ..
        } = unmasked(1, 1, UnmaskedImageOcclusionPart::Markup).await
        else {
            panic!("no markup");
        };
        let markup = String::from_utf8(contents).unwrap();
        assert_eq!(media_type, "image/svg+xml");
        assert!(
            markup.contains("<circle") && !markup.contains("<rect"),
            "{markup}"
        );
        assert_eq!(
            unmasked(1, 2, UnmaskedImageOcclusionPart::Image).await,
            UnmaskedImageOcclusionFile::NotFound
        );
        assert_eq!(
            unmasked(3, 1, UnmaskedImageOcclusionPart::Image).await,
            UnmaskedImageOcclusionFile::NotFound
        );

        // Without markup
        let (no_markup, _) =
            create_image_occlusion_note(&pool, parser.id, "unmask-plain", |s| s).await;
        std::fs::write(
            &list_note_image_occlusions(&pool, no_markup, &get_all_parsers())
                .await
                .unwrap()[0]
                .clozes_filepath,
            r#"<svg width="40" height="30" xmlns="http://www.w3.org/2000/svg"><g class="layer" id="markup-group"><title>Markup</title></g><g class="layer" id="clozes-group"><title>Clozes</title><rect x="1" y="1" width="5" height="5"/></g></svg>"#,
        )
        .unwrap();
        let request = UnmaskedImageOcclusionRequest {
            note_id: no_markup,
            card_order: 1,
            order: 1,
            part: UnmaskedImageOcclusionPart::Markup,
        };
        assert_eq!(
            unmasked_image_occlusion(&pool, &request, &get_all_parsers())
                .await
                .unwrap(),
            UnmaskedImageOcclusionFile::NoMarkup
        );

        // A back that reveals the whole note masks nothing
        let (full_note, _) = create_image_occlusion_note(&pool, parser.id, "unmask-full", |s| {
            s.replace(
                r#"back_reveal = "only_answered""#,
                r#"back_reveal = "full_note""#,
            )
            .replace("back_emphasis = true", "back_emphasis = false")
        })
        .await;
        assert_eq!(
            review_image_occlusions(&pool, full_note).await,
            vec![None, None]
        );

        // Nor does a card without image occlusions
        let (plain, _) = create_image_occlusion_note(&pool, parser.id, "unmask-none", |_| {
            "{{Paris}}".to_string()
        })
        .await;
        assert_eq!(review_image_occlusions(&pool, plain).await, vec![None]);
    }

    /// A note's settings may name any path, but only what renders may read is served.
    #[sqlx::test]
    async fn test_unmasked_image_occlusion_outside_collection(pool: SqlitePool) -> () {
        use crate::api::parser::tests::create_parser_helper;

        // Not in the collection's directories, which are in /tmp/spares under tests
        let outside = std::env::temp_dir().join(format!("spares-unmask-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&outside).unwrap();
        let outside_image = outside.join("secret.png");
        let parser = create_parser_helper(&pool, "markdown").await;
        let (note_id, image) =
            create_image_occlusion_note(&pool, parser.id, "unmask-outside", |s| s).await;
        std::fs::write(&outside_image, &image).unwrap();
        let data = &list_note_image_occlusions(&pool, note_id, &get_all_parsers())
            .await
            .unwrap()[0];
        let original =
            crate::parsers::media_paths::to_portable_media_path(&data.original_image_filepath)
                .unwrap_or_else(|| data.original_image_filepath.clone())
                .display()
                .to_string();
        let note: (String,) = sqlx::query_as("SELECT data FROM note WHERE id = ?")
            .bind(note_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        // As a sync could leave it: saving the note would move the image into the collection
        sqlx::query("UPDATE note SET data = ? WHERE id = ?")
            .bind(
                note.0
                    .replace(&original, &outside_image.display().to_string()),
            )
            .bind(note_id)
            .execute(&pool)
            .await
            .unwrap();
        for part in [
            UnmaskedImageOcclusionPart::Image,
            UnmaskedImageOcclusionPart::Markup,
        ] {
            let request = UnmaskedImageOcclusionRequest {
                note_id,
                card_order: 1,
                order: 1,
                part,
            };
            // The note doesn't parse with it (see `read_image_occlusion_data`), and if it did, the
            // file still wouldn't be read
            let found = unmasked_image_occlusion(&pool, &request, &get_all_parsers()).await;
            assert!(
                !matches!(found, Ok(UnmaskedImageOcclusionFile::File { .. })),
                "{found:?}"
            );
        }
        std::fs::remove_dir_all(outside).unwrap();
    }

    #[sqlx::test]
    async fn test_get_and_update_review(pool: sqlx::SqlitePool) -> () {
        // Create note
        let (_note, _cards) = create_note(&pool).await;
        let now = Utc::now();

        // Get review
        let review_res = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await;
        assert!(review_res.is_ok());
        let review_card_opt = review_res.unwrap();
        assert!(review_card_opt.is_some());
        let review_card = review_card_opt.unwrap();
        assert_eq!(review_card.parser_name, "markdown".to_string());

        // Get old card
        let old_card_res: Result<Card, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
                .bind(review_card.card_id)
                .fetch_one(&pool)
                .await;
        assert!(old_card_res.is_ok());
        let old_card = old_card_res.unwrap();

        // Get statistics
        let request = StatisticsRequest {
            scheduler_name: "fsrs".to_string(),
            date: now,
            tz: None,
        };
        let statistics_res = get_statistics(&pool, request).await;
        assert!(statistics_res.is_ok());
        let statistics_response = statistics_res.unwrap();
        assert_eq!(
            statistics_response.due_count_by_state.get(&NEW_CARD_STATE),
            Some(&3)
        );
        assert_eq!(
            statistics_response.due_count_by_state.values().sum::<u32>(),
            3
        );
        assert_eq!(statistics_response.advance_safe_count, 0);
        assert_eq!(statistics_response.postpone_safe_count, 0);

        // Update review
        let request = SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id: review_card.card_id,
                rating: 4,
                recall_duration: Duration::seconds(5),
                rate_duration: Duration::seconds(5),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        };
        let submit_review_res = submit_study_action(&pool, request, now).await;
        assert!(submit_review_res.is_ok());

        // Check database and verify card is now due later
        let new_card_res: Result<Card, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
                .bind(review_card.card_id)
                .fetch_one(&pool)
                .await;
        assert!(new_card_res.is_ok());
        let new_card = new_card_res.unwrap();
        assert!(new_card.due > old_card.due);
    }

    #[sqlx::test]
    async fn test_bury_until_later_today_hides_card_while_others_remain(
        pool: sqlx::SqlitePool,
    ) -> () {
        // create_note_helper creates 3 notes, 1 card each
        let _ = create_note(&pool).await;
        let all_cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(all_cards.len(), 3);

        let now = Utc::now();

        // Initialize last_unburied = today so subsequent get_review_card calls don't unbury
        let _ = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();

        // Bury card_a as BuriedUntilLaterToday
        let card_a_id = all_cards[0].id;
        crate::api::card::update_cards(
            &pool,
            crate::schema::card::UpdateCardsRequest {
                selector: crate::schema::card::CardsSelector::Ids(vec![card_a_id]),
                desired_retention: None,
                special_state: Some(Some(
                    crate::schema::card::SpecialStateUpdate::BuriedUntilLaterToday,
                )),
                due: Some(now),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        // Next review card should NOT be card_a (it's buried, 2 normal cards remain)
        let review = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_ne!(
            review.card_id, card_a_id,
            "BuriedUntilLaterToday card should not be shown while normal cards remain"
        );

        // Confirm the card is still in BuriedUntilLaterToday state
        let card_a: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_a_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            card_a.special_state,
            Some(SpecialState::BuriedUntilLaterToday)
        );
    }

    #[sqlx::test]
    async fn test_bury_until_later_today_reappears_when_no_normal_cards(
        pool: sqlx::SqlitePool,
    ) -> () {
        // create_note_helper creates 3 notes, 1 card each
        let _ = create_note(&pool).await;
        let all_cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(all_cards.len(), 3);

        let now = Utc::now();

        // Initialize last_unburied = today
        let _ = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();

        // Bury card_a (index 0) as BuriedUntilLaterToday
        let card_a_id = all_cards[0].id;
        crate::api::card::update_cards(
            &pool,
            crate::schema::card::UpdateCardsRequest {
                selector: crate::schema::card::CardsSelector::Ids(vec![card_a_id]),
                desired_retention: None,
                special_state: Some(Some(
                    crate::schema::card::SpecialStateUpdate::BuriedUntilLaterToday,
                )),
                due: Some(now),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        // Rate the remaining 2 normal cards (rating=4 schedules them far in the future)
        let scheduler = get_scheduler_from_string("fsrs").unwrap();
        for card in &all_cards[1..] {
            rate_card(
                &pool,
                scheduler.as_ref(),
                crate::schema::review::RatingSubmission {
                    card_id: card.id,
                    rating: 4,
                    recall_duration: Duration::seconds(5),
                    rate_duration: Duration::seconds(2),
                    tag_id: None,
                },
                now,
                false,
            )
            .await
            .unwrap();
        }

        // card_a (BuriedUntilLaterToday) should now be the only reviewable card
        let review = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();
        assert!(
            review.is_some(),
            "Expected BuriedUntilLaterToday card to reappear when no normal cards remain"
        );
        assert_eq!(
            review.unwrap().card_id,
            card_a_id,
            "Expected card_a to be returned"
        );
    }

    #[sqlx::test]
    async fn test_bury_until_later_today_fifo_ordering(pool: sqlx::SqlitePool) -> () {
        // create_note_helper creates 3 notes, 1 card each
        let _ = create_note(&pool).await;
        let all_cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(all_cards.len(), 3);

        let now = Utc::now();

        // Initialize last_unburied = today
        let _ = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();

        let card_a_id = all_cards[0].id;
        let card_b_id = all_cards[1].id;
        let card_c_id = all_cards[2].id;

        // Bury all 3 cards with increasing timestamps (t1 < t2 < t3)
        let t1 = now;
        let t2 = now + Duration::seconds(1);
        let t3 = now + Duration::seconds(2);

        for (id, t) in [(card_a_id, t1), (card_b_id, t2), (card_c_id, t3)] {
            crate::api::card::update_cards(
                &pool,
                crate::schema::card::UpdateCardsRequest {
                    selector: crate::schema::card::CardsSelector::Ids(vec![id]),
                    desired_retention: None,
                    special_state: Some(Some(
                        crate::schema::card::SpecialStateUpdate::BuriedUntilLaterToday,
                    )),
                    due: Some(t),
                    flag: None,
                    tags: UpdateTags::None,
                },
                now,
                false,
            )
            .await
            .unwrap();
        }

        // First review should be card_a (earliest burial timestamp t1)
        let review1 = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            review1.card_id, card_a_id,
            "card_a (earliest burial) should come first"
        );

        // Re-bury card_a with a later timestamp (t4 > t3), pushing it to the back
        let t4 = now + Duration::seconds(3);
        crate::api::card::update_cards(
            &pool,
            crate::schema::card::UpdateCardsRequest {
                selector: crate::schema::card::CardsSelector::Ids(vec![card_a_id]),
                desired_retention: None,
                special_state: Some(Some(
                    crate::schema::card::SpecialStateUpdate::BuriedUntilLaterToday,
                )),
                due: Some(t4),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        // Now card_b (t2) should be first, then card_c (t3), then card_a (t4)
        let review2 = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            review2.card_id, card_b_id,
            "card_b should be shown after card_a is re-buried to the back"
        );
    }

    #[sqlx::test]
    async fn test_bury_until_later_today_unburied_next_day(pool: sqlx::SqlitePool) -> () {
        // create_note_helper creates 3 notes, 1 card each
        let _ = create_note(&pool).await;
        let all_cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();

        let now = Utc::now();

        // Initialize last_unburied = today to prevent immediate unburying
        let _ = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();

        // Bury all cards as BuriedUntilLaterToday
        for card in &all_cards {
            crate::api::card::update_cards(
                &pool,
                crate::schema::card::UpdateCardsRequest {
                    selector: crate::schema::card::CardsSelector::Ids(vec![card.id]),
                    desired_retention: None,
                    special_state: Some(Some(
                        crate::schema::card::SpecialStateUpdate::BuriedUntilLaterToday,
                    )),
                    due: Some(now),
                    flag: None,
                    tags: UpdateTags::None,
                },
                now,
                false,
            )
            .await
            .unwrap();
        }

        // Verify all cards are buried
        let buried_count: i64 =
            sqlx::query_scalar(r"SELECT COUNT(*) FROM card WHERE special_state = ?")
                .bind(SpecialState::BuriedUntilLaterToday)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(buried_count, 3);

        // Simulate next day by calling unbury_cards directly
        let tomorrow = now + Duration::days(1);
        crate::api::card::unbury_cards(&pool, None, tomorrow, false)
            .await
            .unwrap();

        // All cards should now have special_state = NULL
        let still_buried_count: i64 =
            sqlx::query_scalar(r"SELECT COUNT(*) FROM card WHERE special_state = ?")
                .bind(SpecialState::BuriedUntilLaterToday)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            still_buried_count, 0,
            "All BuriedUntilLaterToday cards should be unburied at next-day rollover"
        );
    }

    #[sqlx::test]
    async fn test_get_review_card_by_id_respects_filter(pool: sqlx::SqlitePool) -> () {
        // Create notes (3 notes from helper)
        let created_notes = create_note_helper(&pool).await;
        assert_eq!(created_notes.len(), 3);
        // After the notes, whose cards are due when they're created, so that they're due today
        // even if midnight passes while they're created
        let now = Utc::now();

        // Get all cards (1 per note)
        let all_cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(all_cards.len(), 3);

        // Initialize last_unburied = today so subsequent calls don't unbury
        let _ = get_review_card(
            &pool,
            GetReviewCardRequest { filter: None },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap();

        // Test with filter=None -> should count all 3 cards
        let response = get_review_card_by_id(&pool, all_cards[0].id, None, now, &get_all_parsers())
            .await
            .unwrap()
            .unwrap();
        let total_all: u32 = response.cards_left_by_state.values().sum();
        assert_eq!(total_all, 3);

        // Create a filtered tag whose query matches cards tagged "tag 1"
        // (first two notes have "tag 1", third has none)
        let tag_request = CreateTagRequest {
            name: "test-by-id-filter".to_string(),
            description: String::new(),
            query: Some(r#"tag="tag 1""#.to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag = create_tag(&pool, tag_request, false).await.unwrap();

        // Test with FilteredTag filter -> should count only the 2 cards matching "tag 1"
        let response = get_review_card_by_id(
            &pool,
            all_cards[0].id,
            Some(&GetReviewCardFilterRequest::FilteredTag { tag_id: tag.id }),
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap()
        .unwrap();
        let total_filtered: u32 = response.cards_left_by_state.values().sum();
        assert_eq!(total_filtered, 2);
    }

    #[sqlx::test]
    async fn test_review_card_has_note_updated_at(pool: sqlx::SqlitePool) -> () {
        let now = Utc::now();
        create_note_helper(&pool).await;
        let (card_id, note_id): (CardId, NoteId) =
            sqlx::query_as(r"SELECT id, note_id FROM card ORDER BY id ASC LIMIT 1")
                .fetch_one(&pool)
                .await
                .unwrap();
        let card_note_updated_at = async || {
            get_review_card_by_id(&pool, card_id, None, now, &get_all_parsers())
                .await
                .unwrap()
                .unwrap()
                .note_updated_at
        };
        let note_updated_at: DateTime<Utc> =
            sqlx::query_scalar(r"SELECT updated_at FROM note WHERE id = ?")
                .bind(note_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(card_note_updated_at().await, note_updated_at);

        // As when the note is imported again
        let later = DateTime::from_timestamp(note_updated_at.timestamp() + 60, 0).unwrap();
        sqlx::query(r"UPDATE note SET updated_at = ? WHERE id = ?")
            .bind(later.timestamp())
            .bind(note_id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(card_note_updated_at().await, later);
    }

    /// Three cards, one per note from `create_note_helper`:
    /// - `due`: new, due an hour ago, tagged `tag 1`
    /// - `review`: in review state, due an hour ago, tagged `tag 1`
    /// - `suspended`: new, due a day ago (so it sorts first), suspended, untagged
    ///
    /// An unscoped `c.state=0 limit=1` picks `suspended`; a review snapshot must pick `due`.
    async fn setup_snapshot_cards(
        pool: &SqlitePool,
        now: DateTime<Utc>,
    ) -> (CardId, CardId, CardId) {
        create_note_helper(pool).await;
        let card_ids: Vec<CardId> = sqlx::query_scalar(r"SELECT id FROM card ORDER BY id ASC")
            .fetch_all(pool)
            .await
            .unwrap();
        let [due, review, suspended] = card_ids[..] else {
            panic!("expected 3 cards, got {}", card_ids.len());
        };
        let hour_ago = (now - Duration::hours(1)).timestamp();
        let day_ago = (now - Duration::days(1)).timestamp();
        for (card_id, state, due_at, special_state) in [
            (due, NEW_CARD_STATE, hour_ago, None),
            (review, 2, hour_ago, None),
            (
                suspended,
                NEW_CARD_STATE,
                day_ago,
                Some(SpecialState::Suspended as u8),
            ),
        ] {
            sqlx::query(r"UPDATE card SET state = ?, due = ?, special_state = ? WHERE id = ?")
                .bind(state)
                .bind(due_at)
                .bind(special_state)
                .bind(card_id)
                .execute(pool)
                .await
                .unwrap();
        }
        (due, review, suspended)
    }

    async fn snapshot(pool: &SqlitePool, query: &str, at: DateTime<Utc>) -> ReviewSnapshotResponse {
        create_review_snapshot_tag(
            pool,
            ReviewSnapshotRequest {
                query: query.to_string(),
            },
            at,
        )
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn test_rate_card_deletes_emptied_auto_delete_filtered_tag(pool: SqlitePool) -> () {
        let created_notes = create_note_helper(&pool).await;
        let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(created_notes[2].id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let tag = create_tag(
            &pool,
            CreateTagRequest {
                name: "auto-delete filtered tag".to_string(),
                description: String::new(),
                query: Some(format!("c.id={}", card.id)),
                auto_delete: true,
                reschedule: true,
            },
            false,
        )
        .await
        .unwrap();
        assert_eq!(tag_card_ids(&pool, tag.id).await, vec![card.id]);

        // An Easy rating finishes the only card in the tag.
        let scheduler = get_scheduler_from_string("fsrs").unwrap();
        let now = Utc::now();
        rate_card(
            &pool,
            scheduler.as_ref(),
            RatingSubmission {
                card_id: card.id,
                rating: 4,
                recall_duration: Duration::seconds(5),
                rate_duration: Duration::seconds(2),
                tag_id: Some(tag.id),
            },
            now,
            false,
        )
        .await
        .unwrap();

        let tag_count: i64 = sqlx::query_scalar(r"SELECT COUNT(*) FROM tag WHERE id = ?")
            .bind(tag.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tag_count, 0, "the emptied auto-delete tag must be deleted");
        let review_count: i64 =
            sqlx::query_scalar(r"SELECT COUNT(*) FROM review_log WHERE card_id = ?")
                .bind(card.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(review_count, 1, "the review must still be recorded");
    }

    async fn tag_card_ids(pool: &SqlitePool, tag_id: TagId) -> Vec<CardId> {
        sqlx::query_scalar(r"SELECT card_id FROM card_tag WHERE tag_id = ? ORDER BY card_id")
            .bind(tag_id)
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn test_review_snapshot_limits_count_due_cards_only(pool: SqlitePool) -> () {
        let now = Utc::now();
        let (due, review, _suspended) = setup_snapshot_cards(&pool, now).await;

        let response = snapshot(&pool, "(c.state=0 limit=1) or (c.state=2 limit=5)", now).await;
        assert!(response.rebuilt);
        assert_eq!(response.card_count, 2);
        assert_eq!(
            tag_card_ids(&pool, response.tag_id).await,
            vec![due, review]
        );

        // The snapshot is reviewed through the regular filtered-tag path.
        let review_card = get_review_card(
            &pool,
            GetReviewCardRequest {
                filter: Some(GetReviewCardFilterRequest::FilteredTag {
                    tag_id: response.tag_id,
                }),
            },
            now,
            &get_all_parsers(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(review_card.cards_left_by_state.values().sum::<u32>(), 2);
    }

    #[sqlx::test]
    async fn test_review_snapshot_resumes_same_day_and_rebuilds_next_day(pool: SqlitePool) -> () {
        let now = Utc::now();
        let (due, review, _suspended) = setup_snapshot_cards(&pool, now).await;
        let query = "(c.state=0 limit=1) or (c.state=2 limit=5)";

        let first = snapshot(&pool, query, now).await;
        assert!(first.rebuilt);

        // Whitespace differences map to the same snapshot, which is resumed unchanged.
        let resumed = snapshot(&pool, "(c.state=0  limit=1)  or (c.state=2 limit=5)", now).await;
        assert_eq!(resumed.tag_id, first.tag_id);
        assert_eq!(resumed.tag_name, first.tag_name);
        assert!(!resumed.rebuilt);
        assert_eq!(tag_card_ids(&pool, first.tag_id).await, vec![due, review]);

        // Finishing today's set must not make room for more cards today.
        sqlx::query(r"DELETE FROM card_tag WHERE tag_id = ?")
            .bind(first.tag_id)
            .execute(&pool)
            .await
            .unwrap();
        let finished = snapshot(&pool, query, now).await;
        assert!(!finished.rebuilt);
        assert_eq!(finished.card_count, 0);

        // The next day, the tag is rebuilt from what is due then, and stale filtered-tag
        // scheduler data is dropped.
        let tag_key = first.tag_id.to_string();
        sqlx::query(r"UPDATE card SET custom_data = json_set(custom_data, '$.' || json_quote(?), json('{}')) WHERE id = ?")
            .bind(&tag_key)
            .bind(review)
            .execute(&pool)
            .await
            .unwrap();
        let tomorrow = now + Duration::days(1);
        let next_day = snapshot(&pool, query, tomorrow).await;
        assert_eq!(next_day.tag_id, first.tag_id);
        assert!(next_day.rebuilt);
        assert_eq!(tag_card_ids(&pool, first.tag_id).await, vec![due, review]);
        let tag: Tag = sqlx::query_as(r"SELECT * FROM tag WHERE id = ?")
            .bind(first.tag_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tag.updated_at.timestamp(), tomorrow.timestamp());
        let review_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(review)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(review_card.custom_data.get(&tag_key).is_none());
    }

    #[sqlx::test]
    async fn test_review_snapshot_is_not_reshuffled_by_note_edits(pool: SqlitePool) -> () {
        let now = Utc::now();
        let (due, _review, suspended) = setup_snapshot_cards(&pool, now).await;

        let response = snapshot(&pool, "(c.state=0 limit=1) or (c.state=2 limit=0)", now).await;
        assert_eq!(tag_card_ids(&pool, response.tag_id).await, vec![due]);
        let tag_before: Tag = sqlx::query_as(r"SELECT * FROM tag WHERE id = ?")
            .bind(response.tag_id)
            .fetch_one(&pool)
            .await
            .unwrap();

        // Unscoped, `c.state=0 limit=1` picks the suspended card, so re-evaluating the query on
        // this edit would pull it into the tag. Note edits must never rebuild filtered tags.
        let suspended_note_id: NoteId =
            sqlx::query_scalar(r"SELECT note_id FROM card WHERE id = ?")
                .bind(suspended)
                .fetch_one(&pool)
                .await
                .unwrap();
        update_notes(
            &pool,
            UpdateNotesRequest {
                selector: NotesSelector::Ids(vec![suspended_note_id]),
                parser_id: None,
                data: None,
                keywords: Some(vec!["edited".to_string()]),
                tags: UpdateTags::None,
                custom_data: None,
            },
            now,
            &get_all_parsers(),
            false,
        )
        .await
        .unwrap();

        assert_eq!(tag_card_ids(&pool, response.tag_id).await, vec![due]);
        let tag_after: Tag = sqlx::query_as(r"SELECT * FROM tag WHERE id = ?")
            .bind(response.tag_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tag_after.updated_at, tag_before.updated_at);
    }

    #[test]
    fn review_snapshot_tag_name_preserves_spaces_inside_quotes() {
        assert_eq!(
            review_snapshot_tag_name("(c.state=0  limit=1)  or  tag=math"),
            review_snapshot_tag_name("(c.state=0 limit=1) or tag=math")
        );
        assert_ne!(
            review_snapshot_tag_name(r#""a  b" limit=1"#),
            review_snapshot_tag_name(r#""a b" limit=1"#)
        );
    }
}
