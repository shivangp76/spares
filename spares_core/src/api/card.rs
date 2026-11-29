use std::collections::HashSet;

use chrono::DateTime;
use chrono::Utc;
use serde_json::Map;
use serde_json::Value;
use serde_json::to_value;
use sqlx::AssertSqlSafe;
use sqlx::sqlite::SqlitePool;

use crate::ALLOWED_F64_ERROR;
use crate::Error;
use crate::api::MAX_ROWS_IN_QUERY;
use crate::api::buried_tag::count_bury;
use crate::api::buried_tag::tag_buried_cards;
use crate::api::card_tags;
use crate::api::execute_batched_query;
use crate::api::fetch_review_logs;
use crate::api::fetch_review_logs_for_replay;
use crate::api::placeholders_2d;
use crate::api::preset::CardConfigs;
use crate::api::review::cards_kept_by_reschedule;
use crate::api::review::insert_review;
use crate::api::undo::insert_events;
use crate::api::undo::payloads::ForgetCardPayload;
use crate::api::undo::payloads::Transition;
use crate::api::undo::payloads::UpdateCardPayload;
use crate::api::validate_bury_target;
use crate::config::SparesExternalConfig;
use crate::config::add_specific_easy_dates;
use crate::config::read_external_config;
use crate::ids::IdTable;
use crate::model::Card;
use crate::model::CardId;
use crate::model::EventType;
use crate::model::NEW_CARD_STATE;
use crate::model::NoteId;
use crate::model::RescheduleData;
use crate::model::RescheduleOrigin;
use crate::model::ReviewLog;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::TagId;
use crate::notes_vcs;
use crate::schedulers::BreakOutcome;
use crate::schedulers::BreakPlan;
use crate::schedulers::SrsScheduler;
use crate::schedulers::get_default_scheduler_name;
use crate::schedulers::get_scheduler_from_string;
use crate::schedulers::lapse_sql;
use crate::schema::FilterOptions;
use crate::schema::card::CardResponse;
use crate::schema::card::CardReviewEntry;
use crate::schema::card::CardsSelector;
use crate::schema::card::ForgetCardResponse;
use crate::schema::card::GetLeechesRequest;
use crate::schema::card::ScheduleBreakRequest;
use crate::schema::card::ScheduleBreakResponse;
use crate::schema::card::SpecialStateUpdate;
use crate::schema::card::UpdateCardsRequest;
use crate::schema::card::UpdateCardsResponse;
use crate::search::evaluator::Evaluator;

const DEFAULT_CARDS_LIMIT: usize = 100;

pub async fn get_card(db: &SqlitePool, id: CardId) -> Result<CardResponse, Error> {
    let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(CardResponse::new(&card))
}

/// The card's review log, oldest first, including forget markers and crams. Each entry carries the
/// memory state the card had after it, replayed with the scheduler's current parameters. A cram
/// leaves the memory state as it was, so it carries the same one as the row before it. Times are
/// capped by [`SparesExternalConfig::maximum_answer_time`] when it is set, as statistics count them.
pub async fn get_card_reviews(
    db: &SqlitePool,
    card_id: CardId,
) -> Result<Vec<CardReviewEntry>, Error> {
    let config = read_external_config()?;
    let entry = |review_log: crate::model::ReviewLog, memory_state, lapse| {
        let mut entry = CardReviewEntry::new(review_log, memory_state, lapse);
        if entry.recall_duration.is_some() || entry.rate_duration.is_some() {
            let seconds = |d: Option<i64>| chrono::Duration::seconds(d.unwrap_or(0));
            let (recall, rate) = config
                .cap_answer_time(seconds(entry.recall_duration), seconds(entry.rate_duration));
            entry.recall_duration = entry.recall_duration.map(|_| recall.num_seconds());
            entry.rate_duration = entry.rate_duration.map(|_| rate.num_seconds());
        }
        entry
    };
    let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let review_logs = fetch_review_logs(db, card_id).await?;
    let lapses: HashSet<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT rl.id FROM review_log rl WHERE rl.card_id = ? AND {}",
        lapse_sql("rl")
    )))
    .bind(card_id)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?
    .into_iter()
    .collect();
    // A log of nothing but forget markers and crams has no memory state to replay.
    let Some(latest_review) = review_logs.iter().rev().find(|rl| rl.is_review()) else {
        return Ok(review_logs
            .into_iter()
            .map(|review_log| {
                let lapse = lapses.contains(&review_log.id);
                entry(review_log, None, lapse)
            })
            .collect());
    };
    let scheduler = get_scheduler_from_string(latest_review.scheduler_name.as_str())?;
    // With the steps of the card's preset, as it was rated with
    let configs = CardConfigs::load(db, &config, Some(&[card_id])).await?;
    let history = scheduler.memory_state_history(
        configs.get(card_id),
        review_logs.clone(),
        card.desired_retention,
    )?;
    Ok(review_logs
        .into_iter()
        .zip(history)
        .map(|(review_log, card)| {
            let memory_state =
                (card.state != NEW_CARD_STATE).then_some((card.stability, card.difficulty));
            let lapse = lapses.contains(&review_log.id);
            entry(review_log, memory_state, lapse)
        })
        .collect())
}

pub async fn get_cards(db: &SqlitePool, note_id: NoteId) -> Result<Vec<CardResponse>, Error> {
    let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
        .bind(note_id)
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(cards
        .into_iter()
        .map(|card| CardResponse::new(&card))
        .collect::<Vec<_>>())
}

/// How many cards there are, for the pages [`list_cards`] has.
pub async fn count_cards(db: &SqlitePool) -> Result<i64, Error> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM card")
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(count)
}

pub async fn list_cards(db: &SqlitePool, opts: FilterOptions) -> Result<Vec<CardResponse>, Error> {
    let limit = opts.limit.unwrap_or(DEFAULT_CARDS_LIMIT);
    let offset = (opts.page.unwrap_or(1).saturating_sub(1)) * limit;
    let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card ORDER BY id LIMIT ? OFFSET ?")
        .bind(limit as u32)
        .bind(offset as u32)
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(cards
        .into_iter()
        .map(|card| CardResponse::new(&card))
        .collect::<Vec<_>>())
}

pub(crate) fn build_update_card_payload(
    card_id: CardId,
    existing_card: &Card,
    final_card: &Card,
) -> UpdateCardPayload {
    UpdateCardPayload {
        card_id,
        order: None,
        back_type: None,
        due: (final_card.due != existing_card.due).then_some(Transition {
            before: existing_card.due,
            after: final_card.due,
        }),
        stability: ((final_card.stability - existing_card.stability).abs() > ALLOWED_F64_ERROR)
            .then_some(Transition {
                before: existing_card.stability,
                after: final_card.stability,
            }),
        stability_fast: ((final_card.stability_fast - existing_card.stability_fast).abs()
            > ALLOWED_F64_ERROR)
            .then_some(Transition {
                before: existing_card.stability_fast,
                after: final_card.stability_fast,
            }),
        difficulty: ((final_card.difficulty - existing_card.difficulty).abs() > ALLOWED_F64_ERROR)
            .then_some(Transition {
                before: existing_card.difficulty,
                after: final_card.difficulty,
            }),
        desired_retention: ((final_card.desired_retention - existing_card.desired_retention).abs()
            > ALLOWED_F64_ERROR)
            .then_some(Transition {
                before: existing_card.desired_retention,
                after: final_card.desired_retention,
            }),
        special_state: (final_card.special_state != existing_card.special_state).then_some(
            Transition {
                before: existing_card.special_state,
                after: final_card.special_state,
            },
        ),
        state: (final_card.state != existing_card.state).then_some(Transition {
            before: existing_card.state,
            after: final_card.state,
        }),
        flag: (final_card.flag != existing_card.flag).then_some(Transition {
            before: existing_card.flag,
            after: final_card.flag,
        }),
        custom_data: (final_card.custom_data != existing_card.custom_data).then_some(Transition {
            before: existing_card.custom_data.clone(),
            after: final_card.custom_data.clone(),
        }),
    }
}

/// Logs that `card` was given `due` by hand, as a [`ReviewLogKind::Reschedule`] row.
async fn log_due_set_by_hand(
    db: &SqlitePool,
    card: &Card,
    due: DateTime<Utc>,
    at: DateTime<Utc>,
) -> Result<(), Error> {
    let data = RescheduleData {
        previous_due: card.due,
        due,
        origin: RescheduleOrigin::Manual,
    };
    insert_review(
        db,
        &ReviewLog {
            card_id: Some(card.id),
            reviewed_at: at,
            kind: ReviewLogKind::Reschedule,
            scheduler_name: get_default_scheduler_name().to_string(),
            previous_state: card.state,
            custom_data: to_value(data).unwrap(),
            ..ReviewLog::new()
        },
        None,
    )
    .await?;
    Ok(())
}

/// Changes the cards' desired retention, special state or due date.
///
/// A new due date for a card that is not new is logged as a [`ReviewLogKind::Reschedule`] row of
/// origin [`RescheduleOrigin::Manual`], so that rescheduling keeps it until the card's next review
/// (see `cards_kept_by_reschedule`). With `log`, the change is then a
/// [`EventType::SetCardsDue`] event, whose undo deletes those rows.
#[expect(clippy::too_many_lines)]
pub async fn update_cards(
    db: &SqlitePool,
    body: UpdateCardsRequest,
    at: DateTime<Utc>,
    log: bool,
) -> Result<UpdateCardsResponse, Error> {
    let card_ids = match body.selector {
        CardsSelector::Ids(vec) => vec,
        CardsSelector::Query(query) => {
            let evaluator = Evaluator::new(&query);
            evaluator.get_card_ids(db).await?
        }
    };
    // Checked before any card changes, since filtered tags are the only way tagging can fail
    if !body.tags.is_none() {
        let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
        let filtered = card_tags::filtered_tag_names_on(&mut conn).await?;
        card_tags::updated_tag_names(&[], &body.tags, &filtered)?;
    }
    // A request that only changes tags logs no card changes
    let changes_cards = body.tags.is_none()
        || body.desired_retention.is_some()
        || body.special_state.is_some()
        || body.due.is_some()
        || body.flag.is_some();
    let tagged_card_ids = card_ids.clone();
    let mut card_responses = Vec::new();
    let mut card_payloads: Vec<UpdateCardPayload> = Vec::new();
    let requested_special_state = body.special_state.map(|x| {
        x.map(|y| match y {
            SpecialStateUpdate::Suspended => SpecialState::Suspended,
            SpecialStateUpdate::Buried => SpecialState::UserBuried,
            SpecialStateUpdate::BuriedUntilLaterToday => SpecialState::BuriedUntilLaterToday,
        })
    });
    let mut config = None;
    let mut set_due = false;
    // Cards buried on enough days to be tagged (see `crate::api::buried_tag`)
    let mut buried_card_ids: Vec<CardId> = Vec::new();
    // Pre-fetch and validate all targets before mutating any card so a failure on card N never
    // leaves cards 0..N-1 partially updated.
    let mut existing_cards: Vec<Card> = Vec::with_capacity(card_ids.len());
    for card_id in &card_ids {
        let existing_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        if let Some(Some(SpecialState::UserBuried)) = requested_special_state {
            validate_bury_target(existing_card.special_state)?;
        }
        existing_cards.push(existing_card);
    }
    if let Some(Some(SpecialState::UserBuried)) = requested_special_state {
        config = Some(read_external_config()?);
    }
    for existing_card in existing_cards {
        let card_id = existing_card.id;
        // Update (if empty, use old value)
        let new_desired_retention = body
            .desired_retention
            .unwrap_or(existing_card.desired_retention);
        let new_special_state = requested_special_state.unwrap_or(existing_card.special_state);
        let new_flag = body.flag.unwrap_or(existing_card.flag);
        // In whole seconds, as stored, so that a due date the card already has changes nothing
        let new_due = body.due.map_or(existing_card.due, |due| {
            DateTime::from_timestamp(due.timestamp(), 0).expect("from a valid date")
        });
        if let Some(Some(SpecialState::UserBuried)) = requested_special_state {
            let config = config.as_ref().expect("read above");
            let mut custom_data = existing_card.custom_data.clone();
            if count_bury(&mut custom_data, at, config) {
                buried_card_ids.push(card_id);
            }
            if custom_data != existing_card.custom_data {
                sqlx::query(r"UPDATE card SET custom_data = ? WHERE id = ?")
                    .bind(&custom_data)
                    .bind(card_id)
                    .execute(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            }
        }
        let updated_at: i64 =
        sqlx::query_scalar(r"UPDATE card SET desired_retention = ?, special_state = ?, due = ?, flag = ?, updated_at = ? WHERE id = ? RETURNING updated_at")
            .bind(new_desired_retention)
            .bind(new_special_state)
            .bind(new_due.timestamp())
            .bind(new_flag)
            .bind(at.timestamp())
            .bind(card_id)
            .fetch_one(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let updated_at = DateTime::from_timestamp(updated_at, 0).unwrap();
        let mut updated_card: Card = existing_card.clone();
        updated_card.desired_retention = new_desired_retention;
        updated_card.special_state = new_special_state;
        updated_card.due = new_due;
        updated_card.flag = new_flag;
        updated_card.updated_at = updated_at;
        if new_due != existing_card.due && existing_card.state != NEW_CARD_STATE {
            log_due_set_by_hand(db, &existing_card, new_due, at).await?;
            set_due = true;
        }
        if let Some(new_desired_retention) = body.desired_retention
            && (new_desired_retention - existing_card.desired_retention).abs() > ALLOWED_F64_ERROR
            && updated_card.state != NEW_CARD_STATE
        {
            // Forget markers are kept: `compute_memory_state` needs them to know where to
            // restart the replay.
            let review_logs = fetch_review_logs_for_replay(db, updated_card.id).await?;
            // A card whose log holds nothing but forget markers has no memory state to recompute.
            if let Some(latest_review) = review_logs.iter().rev().find(|rl| rl.is_review()) {
                let scheduler = get_scheduler_from_string(latest_review.scheduler_name.as_str())?;

                // Read once for all of the cards, rather than parsing the settings for each
                if config.is_none() {
                    config = Some(read_external_config()?);
                }
                let config = config.as_ref().expect("read above");
                let configs = CardConfigs::load(db, config, Some(&[updated_card.id])).await?;
                // A card moved since its last review, including by this request, keeps its due
                // date, as in a full reschedule.
                let pinned = cards_kept_by_reschedule(db, config, Some(&[updated_card.id])).await?;
                scheduler
                    .reschedule(
                        db,
                        &configs,
                        vec![(updated_card.clone(), review_logs)],
                        &pinned,
                        at,
                    )
                    .await?;
            }
        }
        // Read the final card state from DB (reschedule may have changed due/stability/difficulty)
        let final_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        if log && changes_cards {
            card_payloads.push(build_update_card_payload(
                card_id,
                &existing_card,
                &final_card,
            ));
        }
        card_responses.push(CardResponse::new(&final_card));
    }
    let event_id = if log && !card_payloads.is_empty() {
        let event_ids = insert_events(
            db,
            &[(
                if set_due {
                    EventType::SetCardsDue
                } else {
                    EventType::UpdateCards
                },
                to_value(&card_payloads).unwrap(),
            )],
            at,
            None,
        )
        .await?;
        Some(*event_ids.first().unwrap())
    } else {
        None
    };
    let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
    let tag_changes = card_tags::update_card_tags_on(&mut tx, &tagged_card_ids, &body.tags).await?;
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    let tagged_note_ids: Vec<NoteId> = tag_changes.note_ids.iter().copied().collect();
    let event_id = if log {
        card_tags::log_card_tag_changes(db, tag_changes, at, event_id)
            .await?
            .or(event_id)
    } else {
        event_id
    };
    notes_vcs::reconcile_after(db, tagged_note_ids, "tag cards").await;
    let event_id = match &config {
        Some(config) if !buried_card_ids.is_empty() => {
            tag_buried_cards(db, &buried_card_ids, config, at, log, event_id).await?
        }
        _ => event_id,
    };
    Ok(UpdateCardsResponse {
        cards: card_responses,
        event_id,
    })
}

/// Applies a list of card updates directly, restoring the `.after` value for each field.
/// Used by the undo system to replay or reverse card state changes.
pub async fn update_card_event(
    db: &SqlitePool,
    payloads: Vec<UpdateCardPayload>,
    log: bool,
) -> Result<(), Error> {
    let at = Utc::now();
    for payload in &payloads {
        let existing_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(payload.card_id)
            .fetch_one(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let new_due = payload.due.as_ref().map_or(existing_card.due, |t| t.after);
        let new_stability = payload
            .stability
            .as_ref()
            .map_or(existing_card.stability, |t| t.after);
        let new_stability_fast = payload
            .stability_fast
            .as_ref()
            .map_or(existing_card.stability_fast, |t| t.after);
        let new_difficulty = payload
            .difficulty
            .as_ref()
            .map_or(existing_card.difficulty, |t| t.after);
        let new_desired_retention = payload
            .desired_retention
            .as_ref()
            .map_or(existing_card.desired_retention, |t| t.after);
        let new_special_state = payload
            .special_state
            .as_ref()
            .map_or(existing_card.special_state, |t| t.after);
        let new_state = payload
            .state
            .as_ref()
            .map_or(existing_card.state, |t| t.after);
        let new_flag = payload
            .flag
            .as_ref()
            .map_or(existing_card.flag, |t| t.after);
        let new_custom_data = payload
            .custom_data
            .as_ref()
            .map_or_else(|| existing_card.custom_data.clone(), |t| t.after.clone());
        sqlx::query(
            r"UPDATE card SET due = ?, stability = ?, stability_fast = ?, difficulty = ?, desired_retention = ?, special_state = ?, state = ?, flag = ?, custom_data = ?, updated_at = ? WHERE id = ?",
        )
        .bind(new_due.timestamp())
        .bind(new_stability)
        .bind(new_stability_fast)
        .bind(new_difficulty)
        .bind(new_desired_retention)
        .bind(new_special_state)
        .bind(new_state)
        .bind(new_flag)
        .bind(&new_custom_data)
        .bind(at.timestamp())
        .bind(payload.card_id)
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    }
    if log && !payloads.is_empty() {
        insert_events(
            db,
            &[(EventType::UpdateCards, to_value(&payloads).unwrap())],
            at,
            None,
        )
        .await?;
    }
    Ok(())
}

/// Schedules a break in reviews (see [`SrsScheduler::schedule_break`]), logged as an
/// [`EventType::ScheduleBreak`] event. The break's days are added to
/// `easy_days.specific_dates` in the collection's settings, so that cards rated before it are kept out of it
/// where their fuzz range allows. Undoing the event puts the cards back, but leaves those dates.
pub async fn schedule_break(
    db: &SqlitePool,
    request: ScheduleBreakRequest,
    at: DateTime<Utc>,
) -> Result<ScheduleBreakResponse, Error> {
    let scheduler = get_scheduler_from_string(&request.scheduler_name)?;
    let config = read_external_config()?;
    let plan = BreakPlan {
        start: request.start.unwrap_or_else(|| config.zone().date(at)),
        days: request.days,
        spread: request.spread,
    };
    let (outcome, event_id) =
        move_cards_past_break(db, scheduler.as_ref(), &config, plan, at, request.dry_run).await?;
    if !request.dry_run {
        add_specific_easy_dates(db, &plan.break_days()).await?;
    }
    Ok(ScheduleBreakResponse {
        start: plan.start,
        end: plan.end(),
        card_count: outcome.card_payloads.len(),
        busiest_day: outcome.busiest_day,
        mean_retrievability: outcome.mean_retrievability,
        event_id,
    })
}

/// The cards' part of [`schedule_break`], without the change to the settings: moves the cards
/// and logs the event, returning its id (none with `dry_run`, or if no card moved).
pub(crate) async fn move_cards_past_break(
    db: &SqlitePool,
    scheduler: &dyn SrsScheduler,
    config: &SparesExternalConfig,
    plan: BreakPlan,
    at: DateTime<Utc>,
    dry_run: bool,
) -> Result<(BreakOutcome, Option<i64>), Error> {
    let outcome = scheduler
        .schedule_break(db, config, plan, at, dry_run)
        .await?;
    if dry_run || outcome.card_payloads.is_empty() {
        return Ok((outcome, None));
    }
    let event_ids = insert_events(
        db,
        &[(
            EventType::ScheduleBreak,
            to_value(&outcome.card_payloads).unwrap(),
        )],
        at,
        None,
    )
    .await?;
    let event_id = event_ids.first().copied();
    Ok((outcome, event_id))
}

pub async fn get_leeches(
    db: &SqlitePool,
    request: GetLeechesRequest,
) -> Result<Vec<CardResponse>, Error> {
    let GetLeechesRequest { scheduler_name } = request;
    let scheduler = get_scheduler_from_string(scheduler_name.as_str())?;
    let cards = scheduler.get_leeches(db).await?;
    let card_responses = cards
        .into_iter()
        .map(|card| CardResponse::new(&card))
        .collect::<Vec<_>>();
    Ok(card_responses)
}

// NOTE: Anki also has the option to "Reset reviews and lapses" when forgetting a card. This is
// never used since past reviews are always needed to keep track of how many cards were reviewed in
// the past on any given day.
#[allow(clippy::too_many_lines)]
pub async fn forget_card(
    db: &SqlitePool,
    card_id: CardId,
    now: DateTime<Utc>,
    log: bool,
) -> Result<ForgetCardResponse, Error> {
    let before_card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let mut card = before_card.clone();
    card.stability = 0.0;
    card.stability_fast = 0.0;
    card.difficulty = 0.0;
    card.due = now;
    card.state = NEW_CARD_STATE;
    card.updated_at = now;
    // Attribute the marker to whichever scheduler last graded this card, so that anything
    // resolving a scheduler from the newest row still finds the right one. A card that has never
    // been reviewed falls back to the default scheduler.
    let scheduler_name: Option<String> = sqlx::query_scalar(
        r"SELECT scheduler_name FROM review_log WHERE card_id = ? AND kind = ?
          ORDER BY reviewed_at DESC, id DESC LIMIT 1",
    )
    .bind(card_id)
    .bind(ReviewLogKind::Review)
    .fetch_optional(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let scheduler_name = scheduler_name.unwrap_or_else(|| get_default_scheduler_name().to_string());

    // Perform the forget marker insert, card reset, and undo event atomically in one transaction.
    let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
    let review_log_id = crate::ids::next_id(&mut tx, IdTable::ReviewLog).await?;
    sqlx::query(
        r"INSERT INTO review_log
            (id, card_id, reviewed_at, kind, rating, scheduler_name, scheduled_time,
             recall_duration, rate_duration, previous_state, tag_id, custom_data, usn)
          VALUES (?, ?, ?, ?, NULL, ?, NULL, NULL, NULL, ?, NULL, ?, -1)",
    )
    .bind(review_log_id)
    .bind(card_id)
    .bind(now.timestamp())
    .bind(ReviewLogKind::Forget)
    .bind(&scheduler_name)
    .bind(before_card.state)
    .bind(Value::Object(Map::new()))
    .execute(&mut *tx)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    sqlx::query("UPDATE card SET stability = ?, stability_fast = ?, difficulty = ?, due = ?, state = ?, updated_at = ? WHERE id = ?")
        .bind(card.stability)
        .bind(card.stability_fast)
        .bind(card.difficulty)
        .bind(card.due.timestamp())
        .bind(card.state)
        .bind(card.updated_at.timestamp())
        .bind(card_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let event_id = if log {
        let payload = UpdateCardPayload {
            card_id,
            order: None,
            back_type: None,
            due: Some(Transition {
                before: before_card.due,
                after: card.due,
            }),
            stability: Some(Transition {
                before: before_card.stability,
                after: card.stability,
            }),
            stability_fast: Some(Transition {
                before: before_card.stability_fast,
                after: card.stability_fast,
            }),
            difficulty: Some(Transition {
                before: before_card.difficulty,
                after: card.difficulty,
            }),
            desired_retention: None,
            special_state: None,
            state: Some(Transition {
                before: before_card.state,
                after: card.state,
            }),
            flag: None,
            custom_data: None,
        };
        let event_ids = crate::api::undo::insert_events_on(
            &mut tx,
            &[(
                EventType::ForgetCard,
                to_value(&ForgetCardPayload {
                    review_log_id,
                    card: payload,
                })
                .unwrap(),
            )],
            now,
            None,
        )
        .await?;
        Some(*event_ids.first().unwrap())
    } else {
        None
    };
    tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    Ok(ForgetCardResponse {
        card: CardResponse::new(&card),
        event_id,
    })
}

pub async fn unbury_cards(
    db: &SqlitePool,
    query: Option<&str>,
    now: DateTime<Utc>,
    log: bool,
) -> Result<(), Error> {
    unbury_cards_logged_as(db, query, now, log.then_some(EventType::UnburyCards)).await
}

/// [`unbury_cards`], logged as an event of `kind`, if any
pub(crate) async fn unbury_cards_logged_as(
    db: &SqlitePool,
    query: Option<&str>,
    now: DateTime<Utc>,
    kind: Option<EventType>,
) -> Result<(), Error> {
    let card_id_filter = if let Some(q) = query {
        let evaluator = Evaluator::new(q);
        let card_ids = evaluator.get_card_ids(db).await?;
        if card_ids.is_empty() {
            return Ok(());
        }
        let ids_str = card_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!(" AND id IN ({})", ids_str)
    } else {
        String::new()
    };
    if let Some(kind) = kind {
        // The write lock up front (`IMMEDIATE`): opening the review page on a new day makes
        // several requests at once, which each unbury. With a transaction that reads first and
        // writes after, the second to write fails at once with "database is locked", which waiting
        // can't help (it can't see what the first committed). This way it waits its turn, and
        // finds nothing buried.
        let mut tx = db
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let select_query = format!(
            "SELECT * FROM card WHERE special_state IN (?, ?, ?){}",
            card_id_filter
        );
        let cards_to_unbury: Vec<Card> = sqlx::query_as(AssertSqlSafe(select_query))
            .bind(SpecialState::UserBuried)
            .bind(SpecialState::SchedulerBuried)
            .bind(SpecialState::BuriedUntilLaterToday)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let update_query = format!(
            "UPDATE card SET special_state = NULL, updated_at = ? WHERE special_state IN (?, ?, ?){}",
            card_id_filter
        );
        sqlx::query(AssertSqlSafe(update_query))
            .bind(now.timestamp())
            .bind(SpecialState::UserBuried)
            .bind(SpecialState::SchedulerBuried)
            .bind(SpecialState::BuriedUntilLaterToday)
            .execute(&mut *tx)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        if !cards_to_unbury.is_empty() {
            let payloads: Vec<UpdateCardPayload> = cards_to_unbury
                .iter()
                .map(|card| UpdateCardPayload {
                    card_id: card.id,
                    order: None,
                    back_type: None,
                    due: None,
                    stability: None,
                    stability_fast: None,
                    difficulty: None,
                    desired_retention: None,
                    special_state: Some(Transition {
                        before: card.special_state,
                        after: None,
                    }),
                    state: None,
                    flag: None,
                    custom_data: None,
                })
                .collect();
            crate::api::undo::insert_events_on(
                &mut tx,
                &[(kind, to_value(&payloads).unwrap())],
                now,
                None,
            )
            .await?;
        }
        tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    } else {
        let update_query = format!(
            "UPDATE card SET special_state = NULL, updated_at = ? WHERE special_state IN (?, ?, ?){}",
            card_id_filter
        );
        sqlx::query(AssertSqlSafe(update_query))
            .bind(now.timestamp())
            .bind(SpecialState::UserBuried)
            .bind(SpecialState::SchedulerBuried)
            .bind(SpecialState::BuriedUntilLaterToday)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    }
    Ok(())
}

pub async fn create_card_tags(
    db: &SqlitePool,
    card_tag_entries: &[(CardId, TagId)],
) -> Result<(), Error> {
    execute_batched_query(
        db,
        card_tag_entries,
        MAX_ROWS_IN_QUERY,
        async |db, chunk| {
            let query_str = format!(
                "INSERT INTO card_tag (card_id, tag_id) VALUES {}",
                placeholders_2d(chunk.len(), 2)
            );
            let mut query = sqlx::query(AssertSqlSafe(query_str));
            for (card_id, tag_id) in chunk {
                query = query.bind(card_id);
                query = query.bind(tag_id);
            }
            query
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            Ok(())
        },
    )
    .await
}

pub async fn delete_card_tags(
    db: &SqlitePool,
    delete_card_tag_entries: &[(CardId, TagId)],
) -> Result<(), Error> {
    execute_batched_query(
        db,
        delete_card_tag_entries,
        MAX_ROWS_IN_QUERY,
        async |db, chunk| {
            let query_str = format!(
                "DELETE FROM card_tag WHERE (card_id, tag_id) IN ({})",
                placeholders_2d(chunk.len(), 2)
            );
            let mut query = sqlx::query(AssertSqlSafe(query_str));
            for (card_id, tag_id) in chunk {
                query = query.bind(card_id);
                query = query.bind(tag_id);
            }
            query
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            Ok(())
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::api::note::create_notes;
    use crate::api::parser::tests::create_parser_helper;
    use crate::model::SpecialState;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::note::UpdateTags;

    #[sqlx::test]
    async fn test_update_card(pool: SqlitePool) -> () {
        // Create parser
        let parser = create_parser_helper(&pool, "markdown").await;

        // Create a note
        let create_note_request_1 = CreateNoteRequest {
            data: "Test data {{1}}".to_string(),
            keywords: vec![],
            tags: vec!["test filtered tag".to_string()],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![create_note_request_1.clone()],
        };
        let create_notes_res =
            create_notes(&pool, request, Utc::now(), &get_all_parsers(), false).await;
        assert!(create_notes_res.is_ok());
        let create_notes_response = create_notes_res.unwrap();

        // Get card id
        let cards = get_cards(&pool, create_notes_response.notes[0].id)
            .await
            .unwrap();
        let card_id = cards[0].id;

        // Update card
        let update_card_request = UpdateCardsRequest {
            selector: CardsSelector::Ids(vec![card_id]),
            desired_retention: None,
            special_state: Some(Some(SpecialStateUpdate::Suspended)),
            due: None,
            flag: None,
            tags: UpdateTags::None,
        };
        let update_card_response =
            update_cards(&pool, update_card_request, Utc::now(), false).await;
        assert!(update_card_response.is_ok());

        // Verify card is updated
        let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(card.special_state, Some(SpecialState::Suspended));
    }

    pub(super) async fn create_single_card(pool: &SqlitePool) -> CardId {
        let parser = create_parser_helper(pool, "markdown").await;
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![CreateNoteRequest {
                data: "Test {{1}}".to_string(),
                keywords: vec![],
                tags: vec![],
                is_suspended: false,
                custom_data: Map::new(),
            }],
        };
        let created = create_notes(pool, request, Utc::now(), &get_all_parsers(), false)
            .await
            .unwrap();
        let cards = get_cards(pool, created.notes[0].id).await.unwrap();
        cards[0].id
    }

    #[sqlx::test]
    async fn test_bury_until_later_today_sets_special_state(pool: SqlitePool) -> () {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();

        let result = update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![card_id]),
                desired_retention: None,
                special_state: Some(Some(SpecialStateUpdate::BuriedUntilLaterToday)),
                due: Some(now),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await;
        assert!(result.is_ok());

        let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            card.special_state,
            Some(SpecialState::BuriedUntilLaterToday)
        );
        assert_eq!(card.due.timestamp(), now.timestamp());
    }

    #[sqlx::test]
    async fn test_rebury_updates_due_timestamp(pool: SqlitePool) -> () {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        let t1 = now;
        let t2 = now + chrono::Duration::seconds(5);

        // Bury at t1
        update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![card_id]),
                desired_retention: None,
                special_state: Some(Some(SpecialStateUpdate::BuriedUntilLaterToday)),
                due: Some(t1),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        // Re-bury at t2 (should push to back of queue)
        update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![card_id]),
                desired_retention: None,
                special_state: Some(Some(SpecialStateUpdate::BuriedUntilLaterToday)),
                due: Some(t2),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            card.special_state,
            Some(SpecialState::BuriedUntilLaterToday)
        );
        assert_eq!(card.due.timestamp(), t2.timestamp());
    }

    #[sqlx::test]
    async fn test_unbury_clears_buried_until_later_today(pool: SqlitePool) -> () {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();

        // Bury as BuriedUntilLaterToday
        update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![card_id]),
                desired_retention: None,
                special_state: Some(Some(SpecialStateUpdate::BuriedUntilLaterToday)),
                due: Some(now),
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        // Unbury
        unbury_cards(&pool, None, now, false).await.unwrap();

        let card: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            card.special_state, None,
            "unbury_cards should clear BuriedUntilLaterToday"
        );
    }

    /// Opening the review page on a new day unburies in several requests at once. They must wait
    /// for each other, rather than fail with "database is locked".
    #[sqlx::test]
    async fn test_concurrent_unburies_do_not_fail(pool: SqlitePool) -> () {
        let card_id = create_single_card(&pool).await;
        for _ in 0..8 {
            let now = Utc::now();
            update_cards(
                &pool,
                UpdateCardsRequest {
                    selector: CardsSelector::Ids(vec![card_id]),
                    desired_retention: None,
                    special_state: Some(Some(SpecialStateUpdate::Buried)),
                    due: Some(now),
                    flag: None,
                    tags: UpdateTags::None,
                },
                now,
                false,
            )
            .await
            .unwrap();
            let tasks: Vec<_> = (0..8)
                .map(|_| {
                    let pool = pool.clone();
                    tokio::spawn(async move {
                        unbury_cards_logged_as(&pool, None, now, Some(EventType::DailyUnbury))
                            .await
                    })
                })
                .collect();
            for task in tasks {
                task.await.unwrap().unwrap();
            }
        }
    }
}

#[cfg(test)]
mod forget_tests {
    use chrono::Duration;
    use serde_json::Map;

    use super::tests::create_single_card;
    use super::*;
    use crate::api::note::create_notes;
    use crate::api::parser::tests::create_parser_helper;
    use crate::api::review::submit_study_action;
    use crate::api::scheduler::reschedule_scheduler;
    use crate::model::ReviewLog;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::note::UpdateTags;
    use crate::schema::review::RatingSubmission;
    use crate::schema::review::StudyAction;
    use crate::schema::review::SubmitStudyActionRequest;

    async fn rate(pool: &SqlitePool, card_id: CardId, rating: u32, at: DateTime<Utc>) {
        submit_study_action(
            pool,
            SubmitStudyActionRequest {
                scheduler_name: "fsrs".to_string(),
                action: StudyAction::Rate(RatingSubmission {
                    card_id,
                    rating,
                    recall_duration: Duration::seconds(5),
                    rate_duration: Duration::seconds(2),
                    tag_id: None,
                }),
                action_id: Some(crate::api::review::new_action_id()),
            },
            at,
        )
        .await
        .unwrap();
    }

    async fn fetch_card(pool: &SqlitePool, card_id: CardId) -> Card {
        sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn forget_card_writes_marker_row(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        rate(&pool, card_id, 3, now - Duration::days(2)).await;
        let before = fetch_card(&pool, card_id).await;
        assert!(before.stability > 0.0, "precondition: card was rated");

        forget_card(&pool, card_id, now, true).await.unwrap();

        let markers: Vec<ReviewLog> =
            sqlx::query_as(r"SELECT * FROM review_log WHERE card_id = ? AND kind = ?")
                .bind(card_id)
                .bind(ReviewLogKind::Forget)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(markers.len(), 1, "exactly one marker row per forget");
        let marker = &markers[0];
        assert_eq!(marker.rating, None, "a forget is not a graded review");
        assert_eq!(marker.recall_duration, None);
        assert_eq!(marker.rate_duration, None);
        assert_eq!(marker.scheduled_time, None);
        assert_eq!(marker.tag_id, None);
        assert_eq!(
            marker.previous_state, before.state,
            "the marker records the state the card was in before the forget"
        );
        assert_eq!(
            marker.scheduler_name, "fsrs",
            "the marker is attributed to the scheduler that last graded the card"
        );
    }

    #[sqlx::test]
    async fn forget_card_on_never_reviewed_card_writes_marker(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        forget_card(&pool, card_id, Utc::now(), true).await.unwrap();

        let (count, scheduler_name): (i64, String) = sqlx::query_as(
            r"SELECT COUNT(*), MAX(scheduler_name) FROM review_log WHERE card_id = ? AND kind = ?",
        )
        .bind(card_id)
        .bind(ReviewLogKind::Forget)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            scheduler_name, "fsrs",
            "with no review to attribute it to, the marker falls back to the default scheduler"
        );
    }

    /// Guards every other `reschedule` assertion in this module. `reschedule`'s `UPDATE` once
    /// bound its parameters out of order, so it matched zero rows and silently did nothing —
    /// which made "forget survives reschedule" pass for entirely the wrong reason.
    #[sqlx::test]
    async fn reschedule_actually_updates_the_card(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        rate(&pool, card_id, 3, now - Duration::days(3)).await;
        rate(&pool, card_id, 3, now - Duration::days(2)).await;

        // Move the card somewhere a correct reschedule will not leave it.
        let bogus_due = (now + Duration::days(3650)).timestamp();
        sqlx::query(r"UPDATE card SET due = ? WHERE id = ?")
            .bind(bogus_due)
            .bind(card_id)
            .execute(&pool)
            .await
            .unwrap();

        reschedule_scheduler(&pool, "fsrs", now).await.unwrap();

        let after = fetch_card(&pool, card_id).await;
        assert_ne!(
            after.due.timestamp(),
            bogus_due,
            "reschedule must actually write to the card row"
        );
    }

    #[sqlx::test]
    async fn forget_survives_reschedule(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        rate(&pool, card_id, 3, now - Duration::days(4)).await;
        rate(&pool, card_id, 3, now - Duration::days(3)).await;
        rate(&pool, card_id, 4, now - Duration::days(2)).await;
        assert!(fetch_card(&pool, card_id).await.stability > 0.0);

        forget_card(&pool, card_id, now, true).await.unwrap();

        reschedule_scheduler(&pool, "fsrs", now).await.unwrap();

        let after = fetch_card(&pool, card_id).await;
        assert_eq!(
            after.stability, 0.0,
            "replaying the log must not resurrect pre-forget stability"
        );
        assert_eq!(after.difficulty, 0.0);
        assert_eq!(after.state, NEW_CARD_STATE);
    }

    /// The other path into `reschedule`. Note the card must be rated *after* the forget: that
    /// block is guarded on `state != NEW_CARD_STATE`, so a just-forgotten card never reaches it
    /// and asserting on one would prove nothing.
    #[sqlx::test]
    async fn forget_survives_desired_retention_change(pool: SqlitePool) {
        let now = Utc::now();
        let (forgotten_id, fresh_id) = create_two_cards(&pool).await;

        rate(&pool, forgotten_id, 3, now - Duration::days(30)).await;
        rate(&pool, forgotten_id, 4, now - Duration::days(20)).await;
        forget_card(&pool, forgotten_id, now - Duration::days(10), true)
            .await
            .unwrap();
        rate(&pool, forgotten_id, 3, now - Duration::days(5)).await;

        // The control: the same single post-forget review, with no history behind it.
        rate(&pool, fresh_id, 3, now - Duration::days(5)).await;

        update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![forgotten_id, fresh_id]),
                desired_retention: Some(0.85),
                special_state: None,
                due: None,
                flag: None,
                tags: UpdateTags::None,
            },
            now,
            false,
        )
        .await
        .unwrap();

        let forgotten = fetch_card(&pool, forgotten_id).await;
        let fresh = fetch_card(&pool, fresh_id).await;
        assert_eq!(
            forgotten.stability, fresh.stability,
            "replay after a desired-retention change must not resurrect pre-forget history"
        );
        assert_eq!(forgotten.difficulty, fresh.difficulty);
    }

    /// Two cards on separate notes, sharing one parser (parser names must be unique).
    async fn create_two_cards(pool: &SqlitePool) -> (CardId, CardId) {
        let parser = create_parser_helper(pool, "markdown").await;
        let note = |data: &str| CreateNoteRequest {
            data: data.to_string(),
            keywords: vec![],
            tags: vec![],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let created = create_notes(
            pool,
            CreateNotesRequest {
                parser_id: parser.id,
                requests: vec![note("First {{1}}"), note("Second {{1}}")],
            },
            Utc::now(),
            &get_all_parsers(),
            false,
        )
        .await
        .unwrap();
        let first = get_cards(pool, created.notes[0].id).await.unwrap()[0].id;
        let second = get_cards(pool, created.notes[1].id).await.unwrap()[0].id;
        (first, second)
    }

    #[sqlx::test]
    async fn rate_after_forget_schedules_as_new(pool: SqlitePool) {
        let now = Utc::now();
        let (forgotten_id, fresh_id) = create_two_cards(&pool).await;

        // A card that was rated, forgotten, then rated again.
        rate(&pool, forgotten_id, 3, now - Duration::days(40)).await;
        rate(&pool, forgotten_id, 3, now - Duration::days(30)).await;
        forget_card(&pool, forgotten_id, now - Duration::days(1), true)
            .await
            .unwrap();
        rate(&pool, forgotten_id, 3, now).await;

        // A card whose only review is that same one.
        rate(&pool, fresh_id, 3, now).await;

        let forgotten = fetch_card(&pool, forgotten_id).await;
        let fresh = fetch_card(&pool, fresh_id).await;
        assert_eq!(
            forgotten.stability, fresh.stability,
            "a review after a forget must be scheduled as a first review, not a lapse"
        );
        assert_eq!(forgotten.difficulty, fresh.difficulty);
        assert_eq!(forgotten.state, fresh.state);
    }

    /// `copy_review_logs_on` backs the `inh:` cloze setting, which promises the new card inherits
    /// the source's "full review history". A forget is part of that history: dropping it would
    /// give the inheriting card the memory state the source would have had if it had never been
    /// forgotten.
    #[sqlx::test]
    async fn inherited_review_logs_carry_forget_markers(pool: SqlitePool) {
        use crate::api::note::copy_review_logs_on;

        let now = Utc::now();
        let (src_id, dst_id) = create_two_cards(&pool).await;
        rate(&pool, src_id, 3, now - Duration::days(30)).await;
        rate(&pool, src_id, 4, now - Duration::days(20)).await;
        forget_card(&pool, src_id, now - Duration::days(10), true)
            .await
            .unwrap();
        rate(&pool, src_id, 3, now - Duration::days(5)).await;

        let mut conn = pool.acquire().await.unwrap();
        copy_review_logs_on(&mut conn, src_id, &[dst_id])
            .await
            .unwrap();
        drop(conn);

        let copied = crate::api::fetch_review_logs_for_replay(&pool, dst_id)
            .await
            .unwrap();
        assert_eq!(copied.len(), 4, "all four rows are inherited");
        assert_eq!(
            copied.iter().filter(|rl| !rl.is_review()).count(),
            1,
            "the forget marker is inherited too"
        );

        // The inherited history must replay to the same place as the source's.
        let scheduler = get_scheduler_from_string("fsrs").unwrap();
        let src_logs = crate::api::fetch_review_logs_for_replay(&pool, src_id)
            .await
            .unwrap();
        let from_src = scheduler
            .compute_memory_state(
                &crate::config::SparesExternalConfig::default(),
                src_logs,
                crate::model::DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        let from_dst = scheduler
            .compute_memory_state(
                &crate::config::SparesExternalConfig::default(),
                copied,
                crate::model::DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(from_dst.stability, from_src.stability);
        assert_eq!(from_dst.difficulty, from_src.difficulty);
    }

    #[sqlx::test]
    async fn forget_does_not_count_as_a_study(pool: SqlitePool) {
        use crate::api::statistics::get_statistics;
        use crate::schema::review::StatisticsRequest;

        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        rate(&pool, card_id, 3, now).await;

        let request = || StatisticsRequest {
            scheduler_name: "fsrs".to_string(),
            date: now,
            tz: None,
        };
        let before = get_statistics(&pool, request()).await.unwrap();
        forget_card(&pool, card_id, now, true).await.unwrap();
        let after = get_statistics(&pool, request()).await.unwrap();

        assert_eq!(
            before.cards_studied_count, after.cards_studied_count,
            "forgetting a card is not studying it"
        );
        assert_eq!(before.recall_duration, after.recall_duration);
        assert_eq!(before.rate_duration, after.rate_duration);
    }

    #[sqlx::test]
    async fn review_history_counts_reviews_per_day(pool: SqlitePool) {
        use crate::api::statistics::get_review_history;
        use crate::helpers::study_date;
        use crate::schema::review::ReviewHistoryRequest;

        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        let earlier = now - Duration::days(3);
        rate(&pool, card_id, 3, earlier).await;
        rate(&pool, card_id, 1, now).await;
        rate(&pool, card_id, 3, now).await;
        forget_card(&pool, card_id, now, true).await.unwrap();

        let history = get_review_history(&pool, ReviewHistoryRequest::default())
            .await
            .unwrap();
        let local_date = |at: DateTime<Utc>| study_date(at, crate::api::queue::tests::zone());
        assert_eq!(history.today, local_date(Utc::now()));
        assert_eq!(history.review_count_by_date.len(), 2);
        assert_eq!(history.review_count_by_date[&local_date(earlier)], 1);
        // Forgetting is not a review
        assert_eq!(history.review_count_by_date[&local_date(now)], 2);
    }

    #[sqlx::test]
    async fn card_reviews_mark_lapses(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        // Easy graduates the card to review, so the first Again is a lapse and the second, in
        // relearning, is not.
        rate(&pool, card_id, 4, now - Duration::days(10)).await;
        rate(&pool, card_id, 1, now - Duration::days(1)).await;
        rate(&pool, card_id, 1, now).await;

        let entries = get_card_reviews(&pool, card_id).await.unwrap();
        assert_eq!(
            entries.iter().map(|e| e.lapse).collect::<Vec<_>>(),
            vec![false, true, false]
        );
    }

    #[sqlx::test]
    async fn card_reviews_replay_memory_state_through_forget(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        let now = Utc::now();
        rate(&pool, card_id, 3, now - Duration::days(4)).await;
        rate(&pool, card_id, 3, now - Duration::days(2)).await;
        forget_card(&pool, card_id, now - Duration::days(1), true)
            .await
            .unwrap();
        rate(&pool, card_id, 4, now).await;

        let entries = get_card_reviews(&pool, card_id).await.unwrap();
        let kinds = entries.iter().map(|e| e.kind).collect::<Vec<_>>();
        assert_eq!(
            kinds,
            vec![
                ReviewLogKind::Review,
                ReviewLogKind::Review,
                ReviewLogKind::Forget,
                ReviewLogKind::Review
            ],
            "oldest first, forget markers included"
        );
        assert!(entries[0].stability.is_some_and(|s| s > 0.0));
        assert_eq!(entries[0].rating, Some(3));
        assert_eq!(entries[0].scheduler_name, "fsrs");
        assert_eq!(entries[0].recall_duration, Some(5));
        assert_eq!(
            entries[2].stability, None,
            "a forget leaves no memory state"
        );
        assert_eq!(entries[2].difficulty, None);
        assert_eq!(entries[2].rating, None);

        let card = fetch_card(&pool, card_id).await;
        let last = entries.last().unwrap();
        assert!((last.stability.unwrap() - card.stability).abs() < ALLOWED_F64_ERROR);
        assert!((last.difficulty.unwrap() - card.difficulty).abs() < ALLOWED_F64_ERROR);
    }

    #[sqlx::test]
    async fn card_reviews_of_unreviewed_card_is_empty(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        assert!(get_card_reviews(&pool, card_id).await.unwrap().is_empty());
    }

    #[sqlx::test]
    async fn card_reviews_of_forget_only_log_has_no_memory_state(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        forget_card(&pool, card_id, Utc::now(), true).await.unwrap();

        let entries = get_card_reviews(&pool, card_id).await.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, ReviewLogKind::Forget);
        assert_eq!(entries[0].stability, None);
    }

    #[sqlx::test]
    async fn card_reviews_of_missing_card_is_an_error(pool: SqlitePool) {
        assert!(get_card_reviews(&pool, 12_345).await.is_err());
    }

    #[sqlx::test]
    async fn card_flag_updates_searches_and_undoes(pool: SqlitePool) {
        let card_id = create_single_card(&pool).await;
        assert_eq!(
            fetch_card(&pool, card_id).await.flag,
            crate::model::CardFlag::None
        );

        let now = Utc::now();
        let res = update_cards(
            &pool,
            UpdateCardsRequest {
                selector: CardsSelector::Ids(vec![card_id]),
                desired_retention: None,
                special_state: None,
                due: None,
                flag: Some(crate::model::CardFlag::Red),
                tags: crate::schema::note::UpdateTags::None,
            },
            now,
            true,
        )
        .await
        .unwrap();
        assert_eq!(res.cards[0].flag, crate::model::CardFlag::Red);
        assert_eq!(
            Evaluator::new("c.flag=red")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            vec![card_id]
        );
        assert_eq!(
            Evaluator::new("c.flag=1")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            vec![card_id]
        );
        assert_eq!(
            Evaluator::new("c.flag!=none")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            vec![card_id]
        );
        assert_eq!(
            Evaluator::new("c.flag=blue")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            Vec::<i64>::new()
        );

        // Undo restores `CardFlag::None`; redo restores `CardFlag::Red`.
        crate::api::undo::undo_event(
            &pool,
            crate::schema::undo::UndoEventRequest {
                event_id: None,
                undo_group: false,
            },
        )
        .await
        .unwrap();
        assert_eq!(
            fetch_card(&pool, card_id).await.flag,
            crate::model::CardFlag::None
        );

        crate::api::undo::redo_event(
            &pool,
            crate::schema::undo::RedoEventRequest {
                event_id: None,
                redo_group: false,
            },
        )
        .await
        .unwrap();
        assert_eq!(
            fetch_card(&pool, card_id).await.flag,
            crate::model::CardFlag::Red
        );
    }
}
