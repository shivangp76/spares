//! Forward workload simulator for FSRS collections.
//!
//! Simulates the collection's own cards forward `N` days across one or more candidate desired
//! retentions, using the configured FSRS parameters, daily limits (global and per-preset,
//! respecting `new_cards_ignore_review_limit`), `new_after_linked_notes` prerequisite gating,
//! sibling burying, leech suspension, easy days / load balancing / sibling dispersal
//! ([`crate::schedulers::placement`]), and empirical review durations from [`StudyPaces`].
//!
//! Can also run `fsrs`'s plain simulator (`fsrs_rs::simulate`) alongside spares' model for direct
//! comparison of how load balancing and linked-note gating shift the real workload.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;

use chrono::DateTime;
use chrono::Days;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use fsrs_rs::MemoryState;
use fsrs_rs::SimulatorConfig;
use itertools::Itertools;
use rand::RngExt;
use rand::SeedableRng;
use rand::distr::Distribution;
use rand::distr::weighted::WeightedIndex;
use rand::rngs::StdRng;
use sqlx::AssertSqlSafe;
use sqlx::SqlitePool;

use crate::Error;
use crate::LibraryError;
use crate::SchedulerErrorKind;
use crate::api::note_position::ensure_note_positions_in;
use crate::api::note_position::position_sql;
use crate::api::preset::cards_with_preset;
use crate::api::preset::preset_index;
use crate::api::preset::preset_sql;
use crate::api::preset::resolve_preset_queries;
use crate::api::statistics::local_time::Zone;
use crate::api::statistics::local_time::day_number;
use crate::api::study_pace::StudyPace;
use crate::api::study_pace::StudyPaces;
use crate::config::BuryNewSiblings;
use crate::config::LeechAction;
use crate::config::NewCardOrder;
use crate::config::SparesExternalConfig;
use crate::config::read_external_config;
use crate::model::NoteId;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::StateId;
use crate::schedulers::CardMemory;
use crate::schedulers::fsrs::utils::Curve;
use crate::schedulers::fsrs::utils::get_fuzz_range;
use crate::schedulers::fsrs::utils::model as fsrs_model;
use crate::schedulers::fsrs::utils::parameters as fsrs_parameters;
use crate::schedulers::placement::easy_day_weight;
use crate::schedulers::placement::sibling_weight;
use crate::schedulers::read::READ_STATE;
use crate::schedulers::recall_schedulers_sql;
use crate::schedulers::state_role;
use crate::schema::review::StateRole;
use crate::schema::statistics::PlainFsrsComparison;
use crate::schema::statistics::PresetWorkloadSummary;
use crate::schema::statistics::SimulateWorkloadRequest;
use crate::schema::statistics::SimulateWorkloadResponse;
use crate::schema::statistics::WorkloadPoint;
use crate::schema::statistics::WorkloadScenario;

const MAX_SIM_DAYS: u32 = 3650;
const MAX_RETENTIONS: usize = 20;
const MIN_RETENTION: f64 = 0.70;
const MAX_RETENTION: f64 = 0.99;
const MAX_SYNTHETIC_NEW_PER_DAY: u32 = 1000;
const MIN_EMPIRICAL_SAMPLES: u64 = 20;
const SIM_SEED: u64 = 0x51A8_E5F5_0000_0001;

const STATE_NEW: StateId = 0;
const STATE_REVIEW: StateId = 2;
const STATE_RELEARNING: StateId = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SimState {
    New,
    Learning,
    Review,
}

#[derive(Clone, Debug)]
struct SimCard {
    note: usize,
    order: i64,
    preset: Option<usize>,
    state: SimState,
    stability: f32,
    stability_fast: f32,
    difficulty: f32,
    /// Simulated day index of the last review (can be negative for reviews before today).
    last_day: i32,
    /// Simulated day index when next due (0 = today, negative = overdue).
    due_day: i32,
    /// First day this card exists (0 for existing cards, `d` for synthetic cards added on day `d`).
    available_day: u32,
    lapses: u32,
    suspended: bool,
}

#[derive(Clone, Debug)]
struct SimNote {
    created_at: i64,
    position: i64,
    prerequisites: Vec<usize>,
    /// True if any later note lists this note as a prerequisite (for `BuryNewSiblings::UnlessBlocking`).
    blocking: bool,
}

#[derive(Clone, Debug)]
struct PresetRules {
    name: Option<String>,
    new_limit: Option<u32>,
    review_limit: Option<u32>,
    new_order: NewCardOrder,
    bury_new_siblings: BuryNewSiblings,
    bury_review_siblings: bool,
    pace_new: StudyPace,
    pace_review: StudyPace,
    pace_relearning: StudyPace,
}

#[derive(Clone, Debug)]
struct RatingProbs {
    /// `[Again, Hard, Good, Easy]` on first review of a new card.
    first: [f32; 4],
    /// `[Hard, Good, Easy]` on a recalled review card.
    review_pass: [f32; 3],
}

impl Default for RatingProbs {
    fn default() -> Self {
        let defaults = SimulatorConfig::default();
        Self {
            first: defaults.first_rating_prob,
            review_pass: defaults.review_rating_prob,
        }
    }
}

#[derive(Clone, Debug)]
struct WorkloadSimInput {
    cards: Vec<SimCard>,
    notes: Vec<SimNote>,
    presets: Vec<PresetRules>,
    top_level: PresetRules,
    config: SparesExternalConfig,
    today: NaiveDate,
    days: u32,
    new_cards_per_day: u32,
    selected_preset: Option<usize>,
    per_preset: bool,
    include_plain_fsrs: bool,
    rating_probs: RatingProbs,
    existing_cards: usize,
    existing_new_cards: usize,
}

#[derive(sqlx::FromRow)]
struct CardRow {
    note_id: NoteId,
    order: i64,
    state: StateId,
    due: i64,
    stability: f64,
    stability_fast: f64,
    difficulty: f64,
    preset: Option<i64>,
    last_reviewed_at: i64,
    lapses: i64,
}

fn invalid_input(message: impl Into<String>) -> Error {
    Error::Library(LibraryError::Scheduler(SchedulerErrorKind::InvalidInput(
        message.into(),
    )))
}

/// Simulates the collection forward `request.days` days for each requested desired retention.
pub async fn simulate_workload(
    db: &SqlitePool,
    scheduler_name: &str,
    request: SimulateWorkloadRequest,
    now: DateTime<Utc>,
) -> Result<SimulateWorkloadResponse, Error> {
    if scheduler_name != "fsrs" {
        return Err(invalid_input(format!(
            "workload simulation is only supported for the `fsrs` scheduler, got `{scheduler_name}`"
        )));
    }
    if request.retentions.is_empty() || request.retentions.len() > MAX_RETENTIONS {
        return Err(invalid_input(format!(
            "`retentions` must have between 1 and {MAX_RETENTIONS} values"
        )));
    }
    for &r in &request.retentions {
        if !r.is_finite() || !(MIN_RETENTION..=MAX_RETENTION).contains(&r) {
            return Err(invalid_input(format!(
                "desired retention must be in {MIN_RETENTION}..={MAX_RETENTION}, got {r}"
            )));
        }
    }
    if request.days == 0 || request.days > MAX_SIM_DAYS {
        return Err(invalid_input(format!(
            "`days` must be between 1 and {MAX_SIM_DAYS}, got {}",
            request.days
        )));
    }
    let new_cards_per_day = request.new_cards_per_day.unwrap_or(0);
    if new_cards_per_day > MAX_SYNTHETIC_NEW_PER_DAY {
        return Err(invalid_input(format!(
            "`new_cards_per_day` must be at most {MAX_SYNTHETIC_NEW_PER_DAY}, got {new_cards_per_day}"
        )));
    }

    let config = read_external_config()?;
    // Validate FSRS parameters up front before loading cards.
    let _ = fsrs_model(&config)?;

    let preset_names: Vec<String> = config.queue.presets.keys().cloned().collect();
    let selected_preset = match request.preset.as_deref() {
        Some(name) => {
            let idx = config
                .queue
                .presets
                .get_index_of(name)
                .ok_or_else(|| invalid_input(format!("unknown preset `{name}`")))?;
            Some(idx)
        }
        None => None,
    };

    let zone = Zone::for_client(request.tz.as_deref(), &config)?;
    let today = zone.date(now);
    let input = load_sim_input(
        db,
        &config,
        zone,
        today,
        request.days,
        new_cards_per_day,
        selected_preset,
        request.per_preset,
        request.include_plain_fsrs,
    )
    .await?;

    let existing_cards = input.existing_cards;
    let existing_new_cards = input.existing_new_cards;
    let days = input.days;
    let retentions = request.retentions;

    let scenarios = run_scenarios(input, retentions).await?;

    Ok(SimulateWorkloadResponse {
        days,
        presets: preset_names,
        existing_cards,
        existing_new_cards,
        new_cards_per_day,
        scenarios,
    })
}

#[cfg_attr(
    target_family = "wasm",
    expect(clippy::unused_async, reason = "natively it awaits rayon's result")
)]
async fn run_scenarios(
    input: WorkloadSimInput,
    retentions: Vec<f64>,
) -> Result<Vec<WorkloadScenario>, Error> {
    #[cfg(not(target_family = "wasm"))]
    {
        use rayon::prelude::*;
        let (tx, rx) = futures::channel::oneshot::channel();
        rayon::spawn(move || {
            let result: Result<Vec<WorkloadScenario>, Error> = retentions
                .into_par_iter()
                .map(|retention| simulate_one(&input, retention))
                .collect();
            let _ = tx.send(result);
        });
        rx.await
            .map_err(|_| Error::Sync("workload simulation task cancelled".to_string()))?
    }
    #[cfg(target_family = "wasm")]
    {
        retentions
            .into_iter()
            .map(|retention| simulate_one(&input, retention))
            .collect()
    }
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
async fn load_sim_input(
    db: &SqlitePool,
    config: &SparesExternalConfig,
    zone: Zone,
    today: NaiveDate,
    days: u32,
    new_cards_per_day: u32,
    selected_preset: Option<usize>,
    per_preset: bool,
    include_plain_fsrs: bool,
) -> Result<WorkloadSimInput, Error> {
    ensure_note_positions_in(db, &config.queue).await?;
    resolve_preset_queries(db, config).await?;

    let suspended = SpecialState::Suspended as u8;
    let review_kind = ReviewLogKind::Review as u8;
    let preset_expr = preset_sql(&config.queue.presets);

    let mut preset_filter = match selected_preset {
        Some(idx) => format!(" AND ({preset_expr}) = {idx}"),
        None => String::new(),
    };
    // Read-only cards are seen at intervals of their own, which FSRS doesn't simulate
    let read_only = config
        .queue
        .presets
        .values()
        .enumerate()
        .filter(|(_, preset)| preset.read_only)
        .map(|(index, _)| index)
        .join(", ");
    if !read_only.is_empty() {
        let _ = write!(
            preset_filter,
            " AND COALESCE(({preset_expr}), -1) NOT IN ({read_only})"
        );
    }
    let recall = recall_schedulers_sql();

    let rows: Vec<CardRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT c.note_id, c.\"order\", c.state, c.due, c.stability, c.stability_fast,
                c.difficulty, ({preset_expr}) AS preset,
                COALESCE(rl.last_rev, c.created_at) AS last_reviewed_at,
                COALESCE(rl.lapses, 0) AS lapses
         FROM card c
         LEFT JOIN (
             SELECT card_id, MAX(reviewed_at) AS last_rev,
                    SUM(CASE WHEN previous_state = {STATE_REVIEW} AND rating = 1
                             AND scheduler_name IN ({recall}) THEN 1 ELSE 0 END) AS lapses
             FROM review_log
             WHERE kind = {review_kind} AND card_id IS NOT NULL
             GROUP BY card_id
         ) rl ON rl.card_id = c.id
         WHERE (c.special_state IS NULL OR c.special_state != {suspended})
           AND c.state != {READ_STATE}{preset_filter}"
    )))
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    let note_ids: Vec<NoteId> = rows.iter().map(|r| r.note_id).unique().collect();
    let mut notes: Vec<SimNote> = Vec::new();
    let mut index_of: HashMap<NoteId, usize> = HashMap::new();

    if !note_ids.is_empty() {
        let mut created: Vec<(NoteId, i64, i64)> = Vec::with_capacity(note_ids.len());
        for chunk in note_ids.chunks(crate::api::MAX_ROWS_IN_QUERY) {
            let ids = chunk.iter().map(|id| id.packed()).join(",");
            let part: Vec<(NoteId, i64, i64)> = sqlx::query_as(AssertSqlSafe(format!(
                "SELECT n.id, n.created_at, COALESCE({}, -1) FROM note n WHERE n.id IN ({ids})",
                position_sql("n"),
            )))
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
            created.extend(part);
        }
        created.sort_by_key(|(id, created_at, position)| (*position, *created_at, id.packed()));
        notes = created
            .into_iter()
            .enumerate()
            .map(|(idx, (id, created_at, position))| {
                index_of.insert(id, idx);
                SimNote {
                    created_at,
                    position,
                    prerequisites: Vec::new(),
                    blocking: false,
                }
            })
            .collect();

        if config.queue.new_after_linked_notes {
            let mut links: Vec<(NoteId, NoteId)> = Vec::new();
            for chunk in note_ids.chunks(crate::api::MAX_ROWS_IN_QUERY) {
                let ids = chunk.iter().map(|id| id.packed()).join(",");
                let part: Vec<(NoteId, NoteId)> = sqlx::query_as(AssertSqlSafe(format!(
                    "SELECT DISTINCT note_id, prerequisite_id FROM note_prerequisite
                     WHERE score <= ? AND note_id IN ({ids})"
                )))
                .bind(config.queue.linked_note_max_score)
                .fetch_all(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
                links.extend(part);
            }
            for (parent, linked) in links {
                if let (Some(&parent_idx), Some(&linked_idx)) =
                    (index_of.get(&parent), index_of.get(&linked))
                    && linked_idx < parent_idx
                    && !notes[parent_idx].prerequisites.contains(&linked_idx)
                {
                    notes[parent_idx].prerequisites.push(linked_idx);
                    notes[linked_idx].blocking = true;
                }
            }
        }
    }

    let today_num = day_number(today);
    let ts_to_day_offset = |ts: i64| -> i32 {
        let dt = DateTime::from_timestamp(ts, 0).unwrap_or_else(|| zone.start_of(today));
        (day_number(zone.date(dt)) - today_num).clamp(i64::from(i32::MIN), i64::from(i32::MAX))
            as i32
    };

    let mut existing_new_cards = 0usize;
    let mut cards: Vec<SimCard> = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(&note_pos) = index_of.get(&row.note_id) else {
            continue;
        };
        let state = match state_role(row.state) {
            Some(StateRole::New) | None => {
                existing_new_cards += 1;
                SimState::New
            }
            Some(StateRole::Learning) => SimState::Learning,
            Some(StateRole::Review | StateRole::Relearning) => SimState::Review,
        };
        let due_day = if state == SimState::New {
            0
        } else {
            ts_to_day_offset(row.due)
        };
        let last_day = if state == SimState::New {
            0
        } else {
            ts_to_day_offset(row.last_reviewed_at).min(0)
        };
        cards.push(SimCard {
            note: note_pos,
            order: row.order,
            preset: preset_index(row.preset),
            state,
            stability: row.stability.max(0.0) as f32,
            stability_fast: row.stability_fast.max(0.0) as f32,
            difficulty: row.difficulty.clamp(1.0, 10.0) as f32,
            last_day,
            due_day,
            available_day: 0,
            lapses: u32::try_from(row.lapses.max(0)).unwrap_or(u32::MAX),
            suspended: false,
        });
    }
    let existing_cards = cards.len();

    // Load study paces for all presets + top-level across New, Review, Relearning.
    let mut needed: HashSet<(Option<usize>, StateId)> = HashSet::new();
    for state in [STATE_NEW, STATE_REVIEW, STATE_RELEARNING] {
        needed.insert((None, state));
        for idx in 0..config.queue.presets.len() {
            needed.insert((Some(idx), state));
        }
    }
    let cards_sql = cards_with_preset(&config.queue.presets);
    let paces = StudyPaces::load(
        db,
        &cards_sql,
        zone,
        config.maximum_answer_seconds(),
        &needed,
    )
    .await?;

    let make_preset_rules =
        |idx: Option<usize>, name: Option<String>, preset: Option<&crate::config::QueuePreset>| {
            PresetRules {
                name,
                new_limit: preset.and_then(|p| p.new_cards_daily_limit),
                review_limit: preset.and_then(|p| p.reviews_daily_limit),
                new_order: preset
                    .and_then(|p| p.new_order)
                    .unwrap_or(config.queue.new_order),
                bury_new_siblings: preset
                    .and_then(|p| p.bury_new_siblings)
                    .unwrap_or(config.queue.bury_new_siblings),
                bury_review_siblings: preset
                    .and_then(|p| p.bury_review_siblings)
                    .unwrap_or(config.queue.bury_review_siblings),
                pace_new: paces.of(idx, STATE_NEW),
                pace_review: paces.of(idx, STATE_REVIEW),
                pace_relearning: paces.of(idx, STATE_RELEARNING),
            }
        };

    let presets: Vec<PresetRules> = config
        .queue
        .presets
        .iter()
        .enumerate()
        .map(|(idx, (name, preset))| make_preset_rules(Some(idx), Some(name.clone()), Some(preset)))
        .collect();
    let top_level = make_preset_rules(None, None, None);

    let rating_probs = load_rating_probs(db).await?;

    Ok(WorkloadSimInput {
        cards,
        notes,
        presets,
        top_level,
        config: config.clone(),
        today,
        days,
        new_cards_per_day,
        selected_preset,
        per_preset,
        include_plain_fsrs,
        rating_probs,
        existing_cards,
        existing_new_cards,
    })
}

async fn load_rating_probs(db: &SqlitePool) -> Result<RatingProbs, Error> {
    let review_kind = ReviewLogKind::Review as u8;
    let rows: Vec<(StateId, i64, i64)> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT previous_state, rating, COUNT(*)
         FROM review_log
         WHERE kind = {review_kind} AND rating BETWEEN 1 AND 4
           AND previous_state IN ({STATE_NEW}, {STATE_REVIEW})
           AND scheduler_name IN ({recall})
         GROUP BY previous_state, rating",
        recall = recall_schedulers_sql(),
    )))
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    let mut first_counts = [0u64; 4];
    let mut pass_counts = [0u64; 3];
    for (state, rating, count) in rows {
        let count = u64::try_from(count.max(0)).unwrap_or(0);
        if state == STATE_NEW && (1..=4).contains(&rating) {
            first_counts[(rating - 1) as usize] += count;
        } else if state == STATE_REVIEW && (2..=4).contains(&rating) {
            pass_counts[(rating - 2) as usize] += count;
        }
    }

    let defaults = RatingProbs::default();
    let first_total: u64 = first_counts.iter().sum();
    let first = if first_total >= MIN_EMPIRICAL_SAMPLES {
        let mut p = [0.0f32; 4];
        for i in 0..4 {
            p[i] = first_counts[i] as f32 / first_total as f32;
        }
        p
    } else {
        defaults.first
    };

    let pass_total: u64 = pass_counts.iter().sum();
    let review_pass = if pass_total >= MIN_EMPIRICAL_SAMPLES {
        let mut p = [0.0f32; 3];
        for i in 0..3 {
            p[i] = pass_counts[i] as f32 / pass_total as f32;
        }
        p
    } else {
        defaults.review_pass
    };

    Ok(RatingProbs { first, review_pass })
}

#[expect(clippy::too_many_lines)]
fn simulate_one(
    input: &WorkloadSimInput,
    desired_retention: f64,
) -> Result<WorkloadScenario, Error> {
    let model = fsrs_model(&input.config)?;
    let curve = Curve::new(&input.config);
    let days = input.days as usize;
    let config = &input.config;

    // Clone existing cards and append synthetic new cards if requested.
    let synthetic_total = days * input.new_cards_per_day as usize;
    let mut cards = Vec::with_capacity(input.cards.len() + synthetic_total);
    cards.extend(input.cards.iter().cloned());
    let mut notes = Vec::with_capacity(input.notes.len() + synthetic_total);
    notes.extend(input.notes.iter().cloned());

    for day in 0..input.days {
        for k in 0..input.new_cards_per_day {
            let note_idx = notes.len();
            notes.push(SimNote {
                created_at: i64::MAX - 10_000_000 + i64::from(day) * 1000 + i64::from(k),
                position: i64::MAX - 10_000_000 + i64::from(day) * 1000 + i64::from(k),
                prerequisites: Vec::new(),
                blocking: false,
            });
            cards.push(SimCard {
                note: note_idx,
                order: 1,
                preset: input.selected_preset,
                state: SimState::New,
                stability: 0.0,
                stability_fast: 0.0,
                difficulty: 5.0,
                last_day: 0,
                due_day: day as i32,
                available_day: day,
                lapses: 0,
                suspended: false,
            });
        }
    }

    // Build note -> cards index and note_unlearned counts (for linked-note gating & sibling ops).
    let mut note_cards: Vec<Vec<usize>> = vec![Vec::new(); notes.len()];
    let mut note_unlearned: Vec<u32> = vec![0; notes.len()];
    for (idx, card) in cards.iter().enumerate() {
        note_cards[card.note].push(idx);
        if matches!(card.state, SimState::New | SimState::Learning) {
            note_unlearned[card.note] += 1;
        }
    }

    // Bucket existing due cards (Learning + Review) by due_day (overdue cards go into day 0).
    let mut due_buckets: Vec<Vec<usize>> = vec![Vec::new(); days + 1];
    let mut due_counts: Vec<u32> = vec![0; days + 1];
    for (idx, card) in cards.iter().enumerate() {
        if matches!(card.state, SimState::Learning | SimState::Review) {
            let bucket = card.due_day.max(0) as usize;
            if bucket < days {
                due_buckets[bucket].push(idx);
                due_counts[bucket] += 1;
            }
        }
    }

    // Build ordered list of all New cards (existing + synthetic), sorted once by preset order.
    let mut new_indices: Vec<usize> = cards
        .iter()
        .enumerate()
        .filter_map(|(idx, c)| (c.state == SimState::New).then_some(idx))
        .collect();
    let mut rng = StdRng::seed_from_u64(SIM_SEED ^ desired_retention.to_bits());
    let random_keys: Vec<u64> = (0..cards.len()).map(|_| rng.random::<u64>()).collect();
    let random_note_keys: Vec<u64> = (0..notes.len()).map(|_| rng.random::<u64>()).collect();

    let rules_for = |preset: Option<usize>| -> &PresetRules {
        preset
            .and_then(|idx| input.presets.get(idx))
            .unwrap_or(&input.top_level)
    };

    new_indices.sort_by_key(|&idx| {
        let card = &cards[idx];
        let note = &notes[card.note];
        let rules = rules_for(card.preset);
        let preset_group = card.preset.unwrap_or(usize::MAX);
        let order_key = match rules.new_order {
            NewCardOrder::Created => (note.position, note.created_at, card.order, 0u64),
            NewCardOrder::NewestFirst => (
                i64::MAX.saturating_sub(note.position),
                i64::MAX.saturating_sub(note.created_at),
                card.order,
                0u64,
            ),
            NewCardOrder::Random => (0, 0, 0, random_keys[idx]),
            NewCardOrder::RandomNote => (0, 0, card.order, random_note_keys[card.note]),
        };
        (card.available_day, preset_group, order_key)
    });

    let first_dist = WeightedIndex::new(input.rating_probs.first)
        .unwrap_or_else(|_| WeightedIndex::new([0.24, 0.094, 0.495, 0.171]).unwrap());
    let pass_dist = WeightedIndex::new(input.rating_probs.review_pass)
        .unwrap_or_else(|_| WeightedIndex::new([0.224, 0.631, 0.145]).unwrap());

    let max_ivl_days = config.maximum_interval.num_days().max(1);
    let use_placement = config.load_balance
        || config.disperse_siblings
        || !config.easy_days.days_to_workload_percentage.is_empty()
        || !config.easy_days.specific_dates.is_empty();

    // Per-day & per-preset accumulators.
    // Slot `input.presets.len()` represents top-level (no preset).
    let preset_slots = input.presets.len() + 1;
    let preset_slot = |preset: Option<usize>| preset.unwrap_or(input.presets.len());

    let mut daily_reviews: Vec<f64> = vec![0.0; days];
    let mut daily_seconds: Vec<f64> = vec![0.0; days];
    let mut preset_reviews: Vec<f64> = vec![0.0; preset_slots];
    let mut preset_seconds: Vec<f64> = vec![0.0; preset_slots];
    let mut preset_new_introduced: Vec<u32> = vec![0; preset_slots];
    let mut total_new_introduced: u32 = 0;

    let bucket_span: usize = if days > 180 { 7 } else { 1 };
    let mut series: Vec<WorkloadPoint> = Vec::with_capacity(days.div_ceil(bucket_span));
    let mut bucket_rev_sum = 0.0f64;
    let mut bucket_sec_sum = 0.0f64;
    let mut bucket_days = 0usize;

    let mut review_siblings_seen: HashSet<usize> = HashSet::new();
    let mut new_siblings_seen: HashSet<usize> = HashSet::new();
    let mut preset_rev_done: Vec<u32> = vec![0; preset_slots];
    let mut preset_new_done: Vec<u32> = vec![0; preset_slots];
    let mut remaining_new: Vec<usize> = new_indices;
    let mut next_remaining_new: Vec<usize> = Vec::with_capacity(remaining_new.len());
    let mut notes_graduated_today: Vec<usize> = Vec::new();

    for day in 0..days {
        let day_i32 = day as i32;
        review_siblings_seen.clear();
        new_siblings_seen.clear();
        notes_graduated_today.clear();
        preset_rev_done.fill(0);
        preset_new_done.fill(0);

        let mut global_rev_cards_done: u32 = 0;
        let mut day_reviews = 0.0f64;
        let mut day_seconds = 0.0f64;

        // 1. Process Learning & Review cards due today.
        let due_today = std::mem::take(&mut due_buckets[day]);
        for card_idx in due_today {
            if cards[card_idx].suspended {
                continue;
            }
            let card_state = cards[card_idx].state;
            let card_preset = cards[card_idx].preset;
            let card_note = cards[card_idx].note;
            let slot = preset_slot(card_preset);
            let rules = rules_for(card_preset);

            // Review cards respect daily limits and sibling burying; Learning cards are never capped.
            if card_state == SimState::Review {
                let global_limit = config.reviews_daily_limit;
                let preset_limit = rules.review_limit.unwrap_or(u32::MAX);
                if global_rev_cards_done >= global_limit || preset_rev_done[slot] >= preset_limit {
                    if day + 1 < days {
                        due_buckets[day + 1].push(card_idx);
                        due_counts[day + 1] += 1;
                    }
                    continue;
                }
                if rules.bury_review_siblings && review_siblings_seen.contains(&card_note) {
                    if day + 1 < days {
                        due_buckets[day + 1].push(card_idx);
                        due_counts[day + 1] += 1;
                    }
                    continue;
                }
                review_siblings_seen.insert(card_note);
                global_rev_cards_done += 1;
                preset_rev_done[slot] += 1;
            } else if card_state == SimState::Learning {
                note_unlearned[card_note] = note_unlearned[card_note].saturating_sub(1);
            }

            let elapsed = f64::from((day_i32 - cards[card_idx].last_day).max(1));
            let memory = CardMemory {
                stability: f64::from(cards[card_idx].stability.max(0.0001)),
                stability_fast: f64::from(if cards[card_idx].stability_fast > 0.0 {
                    cards[card_idx].stability_fast
                } else {
                    cards[card_idx].stability.max(0.0001)
                }),
                difficulty: f64::from(cards[card_idx].difficulty.clamp(1.0, 10.0)),
            };
            let recall_prob = curve.retrievability(memory, elapsed).clamp(0.0, 1.0);
            let fsrs_mem = MemoryState {
                stability: memory.stability as f32,
                difficulty: memory.difficulty as f32,
                stability_fast: memory.stability_fast as f32,
            };
            let next_states = model
                .next_states_with_elapsed_days(
                    Some(fsrs_mem),
                    desired_retention as f32,
                    elapsed as f32,
                )
                .map_err(|e| invalid_input(format!("FSRS step failed: {e:?}")))?;

            let passed = rng.random::<f64>() < recall_prob;
            let (next_state, rev_count, sec_cost) = if passed {
                let chosen = match pass_dist.sample(&mut rng) {
                    0 => next_states.hard,
                    1 => next_states.good,
                    _ => next_states.easy,
                };
                (chosen, 1.0, rules.pace_review.seconds_per_review)
            } else {
                cards[card_idx].lapses += 1;
                let rev_count = rules.pace_relearning.reviews_per_day.max(1.0);
                let sec = rev_count * rules.pace_relearning.seconds_per_review;
                (next_states.again, rev_count, sec)
            };

            day_reviews += rev_count;
            day_seconds += sec_cost;
            preset_reviews[slot] += rev_count;
            preset_seconds[slot] += sec_cost;

            cards[card_idx].state = SimState::Review;
            cards[card_idx].stability = next_state.memory.stability;
            cards[card_idx].stability_fast = next_state.memory.stability_fast;
            cards[card_idx].difficulty = next_state.memory.difficulty;
            cards[card_idx].last_day = day_i32;

            if !passed
                && config.leech.action == LeechAction::Suspend
                && config.leech.acts_on(cards[card_idx].lapses)
            {
                cards[card_idx].suspended = true;
                continue;
            }

            let raw_ivl = (f64::from(next_state.interval).round() as i64).clamp(1, max_ivl_days);
            let next_day = place_sim_day(
                config,
                input.today,
                day,
                raw_ivl,
                elapsed.round() as i64,
                max_ivl_days,
                card_idx,
                card_note,
                &cards,
                &note_cards,
                &due_counts,
                use_placement,
                &mut rng,
            );
            cards[card_idx].due_day = next_day as i32;
            if next_day < days {
                due_buckets[next_day].push(card_idx);
                due_counts[next_day] += 1;
            }
        }

        // 2. Introduce New cards up to global & per-preset limits (respecting links & burying).
        let global_new_cap = if config.new_cards_ignore_review_limit {
            config.new_cards_daily_limit
        } else {
            config.new_cards_daily_limit.min(
                config
                    .reviews_daily_limit
                    .saturating_sub(global_rev_cards_done),
            )
        };
        let mut global_new_done: u32 = 0;

        next_remaining_new.clear();
        for &card_idx in &remaining_new {
            let card = &cards[card_idx];
            if card.available_day > day as u32 {
                next_remaining_new.push(card_idx);
                continue;
            }
            if global_new_done >= global_new_cap {
                next_remaining_new.push(card_idx);
                continue;
            }
            let card_preset = card.preset;
            let card_note = card.note;
            let slot = preset_slot(card_preset);
            let rules = rules_for(card_preset);

            let preset_new_cap = {
                let base = rules.new_limit.unwrap_or(u32::MAX);
                if config.new_cards_ignore_review_limit {
                    base
                } else {
                    let rev_cap = rules.review_limit.unwrap_or(u32::MAX);
                    base.min(rev_cap.saturating_sub(preset_rev_done[slot]))
                }
            };
            if preset_new_done[slot] >= preset_new_cap {
                next_remaining_new.push(card_idx);
                continue;
            }

            // Linked-note prerequisite gating.
            if config.queue.new_after_linked_notes
                && notes[card_note]
                    .prerequisites
                    .iter()
                    .any(|&prereq| note_unlearned[prereq] > 0)
            {
                next_remaining_new.push(card_idx);
                continue;
            }

            // Sibling burying for new cards.
            let bury_siblings = match rules.bury_new_siblings {
                BuryNewSiblings::No => false,
                BuryNewSiblings::Yes => true,
                BuryNewSiblings::UnlessBlocking => !notes[card_note].blocking,
            };
            if bury_siblings && new_siblings_seen.contains(&card_note) {
                next_remaining_new.push(card_idx);
                continue;
            }

            // Study this new card today.
            new_siblings_seen.insert(card_note);
            global_new_done += 1;
            preset_new_done[slot] += 1;
            total_new_introduced += 1;
            preset_new_introduced[slot] += 1;

            let next_states = model
                .next_states_with_elapsed_days(None, desired_retention as f32, 0.0)
                .map_err(|e| invalid_input(format!("FSRS initial step failed: {e:?}")))?;
            let chosen = match first_dist.sample(&mut rng) {
                0 => next_states.again,
                1 => next_states.hard,
                2 => next_states.good,
                _ => next_states.easy,
            };

            let rev_count = rules.pace_new.reviews_per_day.max(1.0);
            let sec_cost = rev_count * rules.pace_new.seconds_per_review;
            day_reviews += rev_count;
            day_seconds += sec_cost;
            preset_reviews[slot] += rev_count;
            preset_seconds[slot] += sec_cost;

            cards[card_idx].state = SimState::Review;
            cards[card_idx].stability = chosen.memory.stability;
            cards[card_idx].stability_fast = chosen.memory.stability_fast;
            cards[card_idx].difficulty = chosen.memory.difficulty;
            cards[card_idx].last_day = day_i32;
            // New cards hold back dependent notes until the next day (matching `projection.rs`).
            notes_graduated_today.push(card_note);

            let raw_ivl = (f64::from(chosen.interval).round() as i64).clamp(1, max_ivl_days);
            let next_day = place_sim_day(
                config,
                input.today,
                day,
                raw_ivl,
                0,
                max_ivl_days,
                card_idx,
                card_note,
                &cards,
                &note_cards,
                &due_counts,
                use_placement,
                &mut rng,
            );
            cards[card_idx].due_day = next_day as i32;
            if next_day < days {
                due_buckets[next_day].push(card_idx);
                due_counts[next_day] += 1;
            }
        }
        std::mem::swap(&mut remaining_new, &mut next_remaining_new);
        for note_idx in notes_graduated_today.drain(..) {
            note_unlearned[note_idx] = note_unlearned[note_idx].saturating_sub(1);
        }

        daily_reviews[day] = day_reviews;
        daily_seconds[day] = day_seconds;

        bucket_rev_sum += day_reviews;
        bucket_sec_sum += day_seconds;
        bucket_days += 1;
        if bucket_days == bucket_span || day + 1 == days {
            let cards_known = compute_cards_known(&cards, &curve, day_i32);
            series.push(WorkloadPoint {
                day: (day + 1) as u32,
                reviews_per_day: bucket_rev_sum / bucket_days as f64,
                minutes_per_day: (bucket_sec_sum / 60.0) / bucket_days as f64,
                cards_known,
            });
            bucket_rev_sum = 0.0;
            bucket_sec_sum = 0.0;
            bucket_days = 0;
        }
    }

    let total_reviews_f64: f64 = daily_reviews.iter().sum();
    let total_seconds: f64 = daily_seconds.iter().sum();
    let days_f64 = days as f64;
    let peak_reviews = daily_reviews.iter().copied().fold(0.0f64, f64::max).round() as u32;
    let peak_minutes = daily_seconds.iter().copied().fold(0.0f64, f64::max) / 60.0;
    let end_day = (days as i32).saturating_sub(1);
    let cards_known_at_end = series.last().map_or_else(
        || compute_cards_known(&cards, &curve, end_day),
        |p| p.cards_known,
    );

    let by_preset = if input.per_preset {
        let mut preset_known = vec![0.0f64; preset_slots];
        for card in &cards {
            if card.state == SimState::Review && !card.suspended {
                let elapsed = f64::from((end_day - card.last_day).max(0));
                let mem = card_memory(card);
                preset_known[preset_slot(card.preset)] += curve.retrievability(mem, elapsed);
            }
        }
        let mut summaries = Vec::new();
        for idx in 0..input.presets.len() {
            if preset_reviews[idx] > 0.0
                || preset_known[idx] > 0.0
                || preset_new_introduced[idx] > 0
            {
                summaries.push(PresetWorkloadSummary {
                    preset: input.presets[idx].name.clone(),
                    avg_reviews_per_day: preset_reviews[idx] / days_f64,
                    avg_minutes_per_day: (preset_seconds[idx] / 60.0) / days_f64,
                    cards_known_at_end: preset_known[idx],
                    new_cards_introduced: preset_new_introduced[idx],
                    total_reviews: preset_reviews[idx].round() as u64,
                });
            }
        }
        let top_slot = input.presets.len();
        if preset_reviews[top_slot] > 0.0
            || preset_known[top_slot] > 0.0
            || preset_new_introduced[top_slot] > 0
        {
            summaries.push(PresetWorkloadSummary {
                preset: None,
                avg_reviews_per_day: preset_reviews[top_slot] / days_f64,
                avg_minutes_per_day: (preset_seconds[top_slot] / 60.0) / days_f64,
                cards_known_at_end: preset_known[top_slot],
                new_cards_introduced: preset_new_introduced[top_slot],
                total_reviews: preset_reviews[top_slot].round() as u64,
            });
        }
        summaries
    } else {
        Vec::new()
    };

    let plain_fsrs = if input.include_plain_fsrs {
        Some(run_plain_fsrs(input, desired_retention)?)
    } else {
        None
    };

    Ok(WorkloadScenario {
        desired_retention,
        avg_reviews_per_day: total_reviews_f64 / days_f64,
        avg_minutes_per_day: (total_seconds / 60.0) / days_f64,
        peak_reviews_per_day: peak_reviews,
        peak_minutes_per_day: peak_minutes,
        cards_known_at_end,
        new_cards_introduced: total_new_introduced,
        total_reviews: total_reviews_f64.round() as u64,
        series,
        by_preset,
        plain_fsrs,
    })
}

fn card_memory(card: &SimCard) -> CardMemory {
    CardMemory {
        stability: f64::from(card.stability.max(0.0001)),
        stability_fast: f64::from(if card.stability_fast > 0.0 {
            card.stability_fast
        } else {
            card.stability.max(0.0001)
        }),
        difficulty: f64::from(card.difficulty.clamp(1.0, 10.0)),
    }
}

fn compute_cards_known(cards: &[SimCard], curve: &Curve, day: i32) -> f64 {
    cards
        .iter()
        .filter(|c| c.state == SimState::Review && !c.suspended)
        .map(|c| {
            let elapsed = f64::from((day - c.last_day).max(0));
            curve.retrievability(card_memory(c), elapsed)
        })
        .sum()
}

#[expect(clippy::too_many_arguments)]
fn place_sim_day(
    config: &SparesExternalConfig,
    today: NaiveDate,
    current_day: usize,
    raw_ivl: i64,
    elapsed_days: i64,
    max_ivl_days: i64,
    card_idx: usize,
    note_idx: usize,
    cards: &[SimCard],
    note_cards: &[Vec<usize>],
    due_counts: &[u32],
    use_placement: bool,
    rng: &mut StdRng,
) -> usize {
    let (min_dur, max_dur) = get_fuzz_range(
        Duration::days(raw_ivl),
        Duration::days(elapsed_days.max(0)),
        Duration::days(max_ivl_days),
        Duration::days(1),
    );
    let min_ivl = min_dur.num_days().max(1);
    let max_ivl = max_dur.num_days().max(min_ivl);
    if min_ivl == max_ivl {
        return current_day + min_ivl as usize;
    }
    if !use_placement {
        let chosen = rng.random_range(min_ivl..=max_ivl);
        return current_day + chosen as usize;
    }

    let sibling_days: Vec<NaiveDate> = if config.disperse_siblings && note_cards[note_idx].len() > 1
    {
        note_cards[note_idx]
            .iter()
            .copied()
            .filter(|&sib| {
                sib != card_idx && cards[sib].state == SimState::Review && !cards[sib].suspended
            })
            .filter_map(|sib| {
                let d = cards[sib].due_day;
                if d >= 0 {
                    today.checked_add_days(Days::new(d as u64))
                } else {
                    today.checked_sub_days(Days::new(u64::from(d.unsigned_abs())))
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    let span = (max_ivl - min_ivl + 1) as usize;
    let mut easy_weights = Vec::with_capacity(span);
    let mut load_weights = Vec::with_capacity(span);
    let mut sib_weights = Vec::with_capacity(span);

    for ivl in min_ivl..=max_ivl {
        let target_day = current_day + ivl as usize;
        let date = today
            .checked_add_days(Days::new(target_day as u64))
            .unwrap_or(today);
        let easy = easy_day_weight(config, date);
        let load = if !config.load_balance || easy == 0.0 {
            1.0
        } else {
            let count = f64::from(due_counts.get(target_day).copied().unwrap_or(0));
            (count / easy + 1.0).powi(-2)
        };
        let sib = if sibling_days.is_empty() {
            1.0
        } else {
            sibling_weight(date, &sibling_days)
        };
        easy_weights.push(easy);
        load_weights.push(load);
        sib_weights.push(sib);
    }

    let combined: Vec<f64> = (0..span)
        .map(|i| easy_weights[i] * load_weights[i] * sib_weights[i])
        .collect();
    let weights = if combined.iter().sum::<f64>() > 0.0 {
        combined
    } else {
        let without_sib: Vec<f64> = (0..span)
            .map(|i| easy_weights[i] * load_weights[i])
            .collect();
        if without_sib.iter().sum::<f64>() > 0.0 {
            without_sib
        } else {
            vec![1.0; span]
        }
    };

    let chosen_offset = WeightedIndex::new(&weights).map_or(0, |dist| dist.sample(rng));
    current_day + (min_ivl as usize) + chosen_offset
}

fn run_plain_fsrs(
    input: &WorkloadSimInput,
    desired_retention: f64,
) -> Result<PlainFsrsComparison, Error> {
    let raw_params = fsrs_parameters(&input.config);
    let filled_params = Arc::new(
        fsrs_rs::check_and_fill_parameters(raw_params)
            .map_err(|e| invalid_input(format!("invalid FSRS parameters: {e:?}")))?,
    );

    let mut existing: Vec<fsrs_rs::Card> = Vec::new();
    let mut active_count = 0usize;
    for (idx, card) in input.cards.iter().enumerate() {
        if matches!(card.state, SimState::Learning | SimState::Review) && !card.suspended {
            active_count += 1;
            let ivl = (card.due_day - card.last_day).max(1) as f32;
            existing.push(fsrs_rs::Card {
                id: (idx + 1) as i64,
                difficulty: card.difficulty.clamp(1.0, 10.0),
                stability: card.stability.max(0.01),
                last_date: card.last_day as f32,
                due: card.due_day as f32,
                interval: ivl,
                reps: 1,
                lapses: card.lapses,
                desired_retention: desired_retention as f32,
                parameters: Arc::clone(&filled_params),
            });
        }
    }

    let synthetic_new = input.days as usize * input.new_cards_per_day as usize;
    let deck_size = active_count + input.existing_new_cards + synthetic_new;
    if deck_size == 0 {
        return Ok(PlainFsrsComparison {
            avg_reviews_per_day: 0.0,
            avg_minutes_per_day: 0.0,
            cards_known_at_end: 0.0,
            total_reviews: 0,
        });
    }

    let pace = &input.top_level;
    let new_sec =
        (pace.pace_new.seconds_per_review * pace.pace_new.reviews_per_day.max(1.0)) as f32;
    let review_sec = pace.pace_review.seconds_per_review as f32;
    let relearn_sec = (pace.pace_relearning.seconds_per_review
        * pace.pace_relearning.reviews_per_day.max(1.0)) as f32;

    let selected_rules = input
        .selected_preset
        .and_then(|idx| input.presets.get(idx))
        .unwrap_or(&input.top_level);
    let learn_limit = selected_rules
        .new_limit
        .map_or(input.config.new_cards_daily_limit, |p| {
            p.min(input.config.new_cards_daily_limit)
        }) as usize;
    let review_limit = selected_rules
        .review_limit
        .map_or(input.config.reviews_daily_limit, |p| {
            p.min(input.config.reviews_daily_limit)
        }) as usize;

    let sim_config = SimulatorConfig {
        deck_size,
        learn_span: input.days as usize,
        max_cost_perday: f32::INFINITY,
        max_ivl: input.config.maximum_interval.num_days().max(1) as f32,
        first_rating_prob: input.rating_probs.first,
        review_rating_prob: input.rating_probs.review_pass,
        learn_limit,
        review_limit,
        new_cards_ignore_review_limit: input.config.new_cards_ignore_review_limit,
        suspend_after_lapses: (input.config.leech.action == LeechAction::Suspend)
            .then_some(input.config.leech.lapses_threshold),
        learning_step_count: input.config.learning_steps.len().clamp(1, 5),
        relearning_step_count: input.config.relearning_steps.len().clamp(1, 5),
        state_rating_costs: [[new_sec; 4], [review_sec; 4], [relearn_sec; 4]],
        ..SimulatorConfig::default()
    };

    let result = fsrs_rs::simulate(
        &sim_config,
        filled_params.as_slice(),
        desired_retention as f32,
        Some(SIM_SEED ^ desired_retention.to_bits()),
        Some(existing),
    )
    .map_err(|e| invalid_input(format!("plain FSRS simulation failed: {e:?}")))?;

    let days_f64 = f64::from(input.days);
    let total_reviews: u64 = result
        .review_cnt_per_day
        .iter()
        .zip(&result.learn_cnt_per_day)
        .map(|(&r, &l)| (r + l) as u64)
        .sum();
    let total_seconds: f64 = result.cost_per_day.iter().map(|&c| f64::from(c)).sum();
    let cards_known_at_end = result
        .memorized_cnt_per_day
        .last()
        .map_or(0.0, |&v| f64::from(v));

    Ok(PlainFsrsComparison {
        avg_reviews_per_day: total_reviews as f64 / days_f64,
        avg_minutes_per_day: (total_seconds / 60.0) / days_f64,
        cards_known_at_end,
        total_reviews,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_input(new_cards: usize, days: u32) -> WorkloadSimInput {
        let mut config = SparesExternalConfig {
            new_cards_daily_limit: 10,
            reviews_daily_limit: 200,
            load_balance: false,
            disperse_siblings: false,
            ..SparesExternalConfig::default()
        };
        config.queue.new_after_linked_notes = false;
        config.queue.bury_new_siblings = BuryNewSiblings::No;
        config.queue.bury_review_siblings = false;

        let notes = (0..new_cards)
            .map(|i| SimNote {
                created_at: i as i64,
                position: i as i64,
                prerequisites: Vec::new(),
                blocking: false,
            })
            .collect();
        let cards = (0..new_cards)
            .map(|i| SimCard {
                note: i,
                order: 1,
                preset: None,
                state: SimState::New,
                stability: 0.0,
                stability_fast: 0.0,
                difficulty: 5.0,
                last_day: 0,
                due_day: 0,
                available_day: 0,
                lapses: 0,
                suspended: false,
            })
            .collect();

        let pace = StudyPace {
            seconds_per_review: 15.0,
            reviews_per_day: 1.0,
        };
        let top_level = PresetRules {
            name: None,
            new_limit: None,
            review_limit: None,
            new_order: NewCardOrder::Created,
            bury_new_siblings: BuryNewSiblings::No,
            bury_review_siblings: false,
            pace_new: pace,
            pace_review: pace,
            pace_relearning: pace,
        };

        WorkloadSimInput {
            cards,
            notes,
            presets: Vec::new(),
            top_level,
            config,
            today: NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(),
            days,
            new_cards_per_day: 0,
            selected_preset: None,
            per_preset: false,
            include_plain_fsrs: true,
            rating_probs: RatingProbs::default(),
            existing_cards: new_cards,
            existing_new_cards: new_cards,
        }
    }

    #[test]
    fn higher_retention_increases_reviews_and_cards_known() {
        let input = synthetic_input(400, 180);
        let low = simulate_one(&input, 0.85).unwrap();
        let mid = simulate_one(&input, 0.90).unwrap();
        let high = simulate_one(&input, 0.95).unwrap();

        assert!(low.avg_reviews_per_day < mid.avg_reviews_per_day);
        assert!(mid.avg_reviews_per_day < high.avg_reviews_per_day);
        assert!(low.cards_known_at_end < high.cards_known_at_end);
        assert_eq!(low.new_cards_introduced, 400);
        assert_eq!(high.new_cards_introduced, 400);
        assert_eq!(low.series.len(), 180);
    }

    #[test]
    fn agrees_reasonably_with_plain_fsrs_when_spares_extras_are_off() {
        let input = synthetic_input(300, 120);
        let scenario = simulate_one(&input, 0.90).unwrap();
        let plain = scenario.plain_fsrs.expect("plain_fsrs requested");

        // Both models simulate the same 300 cards over 120 days at 0.90 retention.
        // Cards known at end should be within 15% of plain FSRS.
        let diff = (scenario.cards_known_at_end - plain.cards_known_at_end).abs();
        assert!(
            diff / plain.cards_known_at_end.max(1.0) < 0.15,
            "spares={} vs plain={}",
            scenario.cards_known_at_end,
            plain.cards_known_at_end
        );
        assert!(plain.avg_reviews_per_day > 0.0);
        assert!(scenario.avg_reviews_per_day > 0.0);
    }

    #[test]
    fn linked_note_gating_throttles_new_card_introduction() {
        let mut input = synthetic_input(50, 10);
        input.config.queue.new_after_linked_notes = true;
        // Chain every note to depend on the previous note: at most 1 new card per day can unlock.
        for i in 1..input.notes.len() {
            input.notes[i].prerequisites.push(i - 1);
            input.notes[i - 1].blocking = true;
        }
        let scenario = simulate_one(&input, 0.90).unwrap();
        // With a 50-note chain over 10 days, at most 10 new cards can be introduced (1/day),
        // even though new_cards_daily_limit is 10/day.
        assert_eq!(scenario.new_cards_introduced, 10);
    }

    #[test]
    fn synthetic_new_cards_per_day_extends_empty_collection() {
        let mut input = synthetic_input(0, 60);
        input.new_cards_per_day = 5;
        let scenario = simulate_one(&input, 0.90).unwrap();
        assert_eq!(scenario.new_cards_introduced, 300);
        assert!(scenario.cards_known_at_end > 200.0);
    }
}
