use std::collections::HashSet;
use std::sync::OnceLock;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Days;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use itertools::Itertools;
use placement::PlacementContext;
use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::rngs::ThreadRng;
use serde_json::Value;
use sqlx::AssertSqlSafe;
use sqlx::SqlitePool;

use crate::Error;
use crate::LibraryError;
use crate::SchedulerErrorKind;
use crate::api::preset::CardConfigs;
use crate::api::undo::payloads::UpdateCardPayload;
use crate::config::SparesExternalConfig;
use crate::config::read_external_config;
use crate::model::Card;
use crate::model::CardId;
use crate::model::RatingId;
use crate::model::ReviewLog;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::StateId;
use crate::schema::review::CardState;
use crate::schema::review::OptimizeResponse;
use crate::schema::review::Rating;
use crate::schema::review::RatingSubmission;
use crate::schema::review::StateRole;

pub(crate) mod fsrs;
pub mod placement;
pub(crate) mod read;

#[cfg(test)]
pub(crate) use fsrs::optimal_interval_days;
#[cfg(test)]
pub(crate) use fsrs::relearning_state;
#[cfg(test)]
pub(crate) use fsrs::review_state;

#[derive(Debug)]
pub struct MoveCardsResult {
    pub card_payloads: Vec<UpdateCardPayload>,
    pub message: String,
}

/// A break in reviews, for [`SrsScheduler::schedule_break`]: no reviews on the `days` days from
/// `start`, and the cards due by its end spread over the `spread` days after it.
#[derive(Clone, Copy, Debug)]
pub struct BreakPlan {
    pub start: NaiveDate,
    pub days: u32,
    pub spread: u32,
}

impl BreakPlan {
    /// The first day after the break.
    pub fn end(&self) -> NaiveDate {
        self.start + Days::new(u64::from(self.days))
    }

    /// The days of the break, in order.
    pub fn break_days(&self) -> Vec<NaiveDate> {
        self.start.iter_days().take(self.days as usize).collect()
    }

    /// The days the cards are spread over, in order.
    pub fn spread_days(&self) -> Vec<NaiveDate> {
        self.end().iter_days().take(self.spread as usize).collect()
    }
}

/// What [`SrsScheduler::schedule_break`] did, or would do.
#[derive(Debug)]
pub struct BreakOutcome {
    /// The moves, as `UpdateCards` logs them.
    pub card_payloads: Vec<UpdateCardPayload>,
    /// The day of the spread with the most cards due, counting the cards that were already due
    /// on it, and how many.
    pub busiest_day: Option<(NaiveDate, u32)>,
    /// The mean predicted recall of the moved cards on their old due dates, and on their new
    /// ones. `None` if no moved card has a review to predict it from.
    pub mean_retrievability: Option<(f64, f64)>,
}

/// What a forgetting curve may need to know of a card's memory, as stored on the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardMemory {
    pub stability: f64,
    pub stability_fast: f64,
    pub difficulty: f64,
}

impl From<&Card> for CardMemory {
    fn from(card: &Card) -> Self {
        Self {
            stability: card.stability,
            stability_fast: card.stability_fast,
            difficulty: card.difficulty,
        }
    }
}

/// See [`SrsScheduler::retrievability`]. Takes a card's memory and the days elapsed since its
/// last review.
pub type RetrievabilityFn = Box<dyn Fn(CardMemory, f64) -> f64 + Send + Sync>;

/// SQL that is true for a lapse in the review log row `alias`: a review in the review state with
/// a rating that the scheduler named in the row's `scheduler_name` rejects with
/// [`SrsScheduler::is_pass`]. Each review is judged by the scheduler that rated it, so a history
/// rated by several schedulers counts every review by its own ratings. Failing during learning or
/// relearning steps is not a lapse.
pub(crate) fn lapse_sql(alias: &str) -> String {
    lapse_sql_for(alias, &all_schedulers())
}

fn lapse_sql_for(alias: &str, schedulers: &[Box<dyn SrsScheduler>]) -> String {
    let failing = schedulers
        .iter()
        .flat_map(|scheduler| {
            let name = scheduler.get_scheduler_name().replace('\'', "''");
            scheduler
                .failing_ratings()
                .into_iter()
                .map(move |id| format!("('{name}', {id})"))
        })
        .join(", ");
    if failing.is_empty() {
        return "0".to_string();
    }
    format!(
        "({alias}.kind = {} AND {alias}.previous_state IN ({}) \
         AND ({alias}.scheduler_name, {alias}.rating) IN (VALUES {failing}))",
        ReviewLogKind::Review as u8,
        states_in(schedulers, &[StateRole::Review])
            .iter()
            .join(", "),
    )
}

/// SQL that is true for a review log row whose rating passed, by the scheduler named in its
/// `scheduler_name` ([`SrsScheduler::is_pass`]), like [`lapse_sql`]: a Seen of `read` passes,
/// though it is FSRS's Again's number. `prefix` is the row's alias and a dot, or nothing.
pub(crate) fn passed_sql(prefix: &str) -> String {
    let failing = all_schedulers()
        .iter()
        .flat_map(|scheduler| {
            let name = scheduler.get_scheduler_name().replace('\'', "''");
            scheduler
                .failing_ratings()
                .into_iter()
                .map(move |id| format!("('{name}', {id})"))
        })
        .join(", ");
    if failing.is_empty() {
        return format!("({prefix}rating IS NOT NULL)");
    }
    format!(
        "({prefix}rating IS NOT NULL AND ({prefix}scheduler_name, {prefix}rating) NOT IN (VALUES {failing}))"
    )
}

/// The names of the schedulers whose ratings measure recall ([`SrsScheduler::measures_recall`]),
/// quoted and comma separated, for SQL's `scheduler_name IN (...)`.
pub(crate) fn recall_schedulers_sql() -> String {
    all_schedulers()
        .iter()
        .filter(|scheduler| scheduler.measures_recall())
        .map(|scheduler| format!("'{}'", scheduler.get_scheduler_name().replace('\'', "''")))
        .join(", ")
}

/// The cards that are not suspended or buried and have at least `threshold` review log rows for
/// which `lapse` is true, with the rows as `rl`.
async fn cards_with_lapses(
    db: &SqlitePool,
    lapse: &str,
    threshold: u32,
) -> Result<Vec<Card>, Error> {
    sqlx::query_as(AssertSqlSafe(format!(
        r"SELECT * FROM card
          WHERE special_state IS NULL
            AND id IN (
              SELECT rl.card_id FROM review_log rl
              WHERE {lapse}
              GROUP BY rl.card_id
              HAVING COUNT(*) >= ?
            )
          ORDER BY due ASC"
    )))
    .bind(threshold)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })
}

/// How many review log rows of `card_id` `lapse` is true for, with the rows as `rl`.
async fn count_lapses(
    db: &mut sqlx::SqliteConnection,
    card_id: CardId,
    lapse: &str,
) -> Result<u32, Error> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM review_log rl WHERE rl.card_id = ? AND {lapse}"
    )))
    .bind(card_id)
    .fetch_one(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })
}

#[async_trait]
pub trait SrsScheduler: Send + Sync {
    fn get_scheduler_name(&self) -> &'static str;

    fn get_ratings(&self) -> Vec<Rating>;

    /// The states this scheduler puts cards in, each with the [`StateRole`] spares treats it as:
    /// the queue, daily limits, sibling burying, placement, lapses and statistics act on roles,
    /// and search (`c.state=<name>`, ignoring case), statistics and card info use the names, so
    /// a name is one word.
    ///
    /// Must include [`crate::model::NEW_CARD_STATE`] with the role [`StateRole::New`], since every
    /// card starts there whatever will schedule it. Two schedulers may give the same id only to
    /// states with the same role, which `test_schedulers_validation` checks: the queue then knows
    /// a card's role from its state alone, without looking up which scheduler last reviewed it.
    fn get_states(&self) -> Vec<CardState>;

    /// Map a `[0, 1]` score to a [`Rating`] using continuous linear
    /// interpolation across the ratings sorted by id (lowest id = worst,
    /// highest id = best).
    ///
    /// Returns an error if the scheduler has no ratings or if `score` is
    /// not a finite value in `[0, 1]`.
    fn rating_from_score(&self, score: f64) -> Result<Rating, Error> {
        if !score.is_finite() || !(0.0..=1.0).contains(&score) {
            return Err(Error::Library(LibraryError::Scheduler(
                SchedulerErrorKind::InvalidInput(format!(
                    "score {score} is not a finite number in [0, 1]"
                )),
            )));
        }
        let mut ratings = self.get_ratings();
        if ratings.is_empty() {
            return Err(Error::Library(LibraryError::Scheduler(
                SchedulerErrorKind::InvalidInput("scheduler returned no ratings".to_string()),
            )));
        }
        ratings.sort_by_key(|r| r.id);
        let last = ratings.len() - 1;
        // `ratings.len()` is nowhere near 2^52, so this conversion never loses
        // meaningful precision — silencing pedantic's blanket concern here.
        #[allow(clippy::cast_precision_loss)]
        let last_f64 = last as f64;
        let position = (score * last_f64).round();
        // `score` is guaranteed in [0, 1] so `position` is always in
        // `[0.0, last_f64]` — never negative, never larger than `last`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let idx = (position as usize).min(last);
        Ok(ratings[idx].clone())
    }

    /// Whether `rating` means the card was remembered. Statistics count it as passed (true
    /// retention, % correct). Every rating but the lowest by default, so with FSRS's ratings,
    /// Again fails and Hard, Good and Easy pass.
    fn is_pass(&self, rating: RatingId) -> bool {
        self.get_ratings()
            .iter()
            .map(|r| r.id)
            .min()
            .is_none_or(|lowest| rating != lowest)
    }

    /// The probability of recalling a card, as a function of its memory and the days since its
    /// last review, under `config`. `None`, the default, if the scheduler has no forgetting curve,
    /// in which case statistics leave retrievability out.
    ///
    /// It returns a function rather than taking the card, so statistics can read the config once
    /// and then apply it to every card.
    fn retrievability(&self, _config: &SparesExternalConfig) -> Option<RetrievabilityFn> {
        None
    }

    /// [`Self::retrievability`] as SQL, for search and the queue's
    /// [`crate::config::ReviewOrder::Retrievability`], where `elapsed` is SQL for the seconds since
    /// the card `c` was last reviewed. It is NULL for a card with no memory state, like a new
    /// card. `None`, the default, if the scheduler has no forgetting curve, in which case its cards
    /// have no retrievability.
    fn retrievability_sql(&self, _config: &SparesExternalConfig, _elapsed: &str) -> Option<String> {
        None
    }

    /// Whether this scheduler's ratings say how well a card was recalled, which statistics of
    /// recall (true retention, the answer buttons, the reviews' classes) and the optimizer count.
    /// True by default; `read`'s Seen says only that the card was shown.
    fn measures_recall(&self) -> bool {
        true
    }

    /// Whether a review session can use this scheduler for every card it shows, as FSRS can.
    /// The same as [`Self::measures_recall`] by default: `read` only rates the cards of a
    /// read-only preset, whatever the session uses.
    fn rates_sessions(&self) -> bool {
        self.measures_recall()
    }

    /// The ratings [`Self::is_pass`] rejects.
    fn failing_ratings(&self) -> Vec<RatingId> {
        self.get_ratings()
            .into_iter()
            .map(|rating| rating.id)
            .filter(|id| !self.is_pass(*id))
            .collect()
    }

    /// The cards that are not suspended or buried and lapsed at least
    /// [`crate::config::LeechConfig::lapses_threshold`] times, counted like [`Self::lapses`].
    async fn get_leeches(&self, db: &SqlitePool) -> Result<Vec<Card>, Error> {
        let config = read_external_config()?;
        cards_with_lapses(db, &lapse_sql("rl"), config.leech.lapses_threshold).await
    }

    /// How many times `card_id` lapsed: was forgotten after it had graduated from its learning
    /// steps, as [`lapse_sql`] decides. [`crate::config::LeechConfig`] acts on this.
    async fn lapses(&self, db: &mut sqlx::SqliteConnection, card_id: CardId) -> Result<u32, Error> {
        count_lapses(db, card_id, &lapse_sql("rl")).await
    }

    /// Returns a rating and when it was reviewed at
    fn generate_review_history(
        &self,
        num_siblings: u32,
        num_reviews: u32,
        first_review_date: DateTime<Utc>,
        rng: &mut ThreadRng,
    ) -> Vec<Vec<(RatingSubmission, DateTime<Utc>)>>;

    /// Note that `RatingId` is used instead of a general `Rating` enum to support different schedulers having different options. For example, FSRS has 4 ratings (Again, Hard, Good, Easy), but another scheduler might just have 2, such as Pass and Fail.
    ///
    /// `review_logs` are the reviews of the card before this one, oldest first, since its last
    /// forget, as the scheduler produced them.
    #[allow(
        clippy::too_many_arguments,
        reason = "the fields of one review, plus the config"
    )]
    fn schedule(
        &self,
        config: &SparesExternalConfig,
        card: &Card,
        review_logs: &[ReviewLog],
        rating: RatingId,
        reviewed_at: DateTime<Utc>,
        recall_duration: Duration,
        rate_duration: Duration,
    ) -> Result<(Card, ReviewLog), Error>;

    /// Returns `Ok(None)` if the card should no longer be in the filtered deck.
    fn filtered_tag_schedule(
        &self,
        filtered_tag_scheduler_data: Option<&Value>,
        card: &Card,
        rating: RatingId,
        reviewed_at: DateTime<Utc>,
        recall_duration: Duration,
    ) -> Result<Option<Value>, Error>;

    fn bury(&self, card: &Card) -> Result<Card, Error> {
        Ok(Card {
            special_state: Some(SpecialState::UserBuried),
            ..card.clone()
        })
    }

    async fn get_advance_safe_count(
        &self,
        db: &SqlitePool,
        requested_date: DateTime<Utc>,
    ) -> Result<u32, Error>;

    async fn get_postpone_safe_count(
        &self,
        db: &SqlitePool,
        requested_date: DateTime<Utc>,
    ) -> Result<u32, Error>;

    async fn advance(
        &self,
        db: &SqlitePool,
        config: &SparesExternalConfig,
        count: u32,
        query: Option<String>,
        requested_date: DateTime<Utc>,
    ) -> Result<MoveCardsResult, Error>;

    async fn postpone(
        &self,
        db: &SqlitePool,
        config: &SparesExternalConfig,
        count: u32,
        query: Option<String>,
        requested_date: DateTime<Utc>,
    ) -> Result<MoveCardsResult, Error>;

    /// Moves every card in review that is due before `plan` ends (and is not suspended or buried)
    /// onto the days after it, starting with the cards a delay harms most. Cards due before a
    /// break that starts after today are left alone, as are cards in learning steps. Logs each move
    /// as a [`ReviewLogKind::Reschedule`] row, unless `dry_run`, which only works out the moves.
    async fn schedule_break(
        &self,
        _db: &SqlitePool,
        _config: &SparesExternalConfig,
        _plan: BreakPlan,
        _at: DateTime<Utc>,
        _dry_run: bool,
    ) -> Result<BreakOutcome, Error> {
        Err(Error::Library(LibraryError::Scheduler(
            SchedulerErrorKind::InvalidInput(format!(
                "the `{}` scheduler cannot schedule a break",
                self.get_scheduler_name()
            )),
        )))
    }

    /// How many reviews [`Self::optimize`] would fit the parameters to now (its `review_count`),
    /// without fitting them, or `None` for a scheduler without parameters.
    async fn optimizable_review_count(
        &self,
        _db: &SqlitePool,
        _config: &SparesExternalConfig,
    ) -> Result<Option<usize>, Error> {
        Ok(None)
    }

    /// Fits the scheduler's parameters to the review history, and scores them against the ones in
    /// `config`. Does not save them.
    async fn optimize(
        &self,
        _db: &SqlitePool,
        _config: &SparesExternalConfig,
    ) -> Result<OptimizeResponse, Error> {
        Err(Error::Library(LibraryError::Scheduler(
            SchedulerErrorKind::InvalidInput(format!(
                "the `{}` scheduler has no parameters to optimize",
                self.get_scheduler_name()
            )),
        )))
    }

    /// The scheduler to replay a card's `review_logs` with: the one that rated its latest review
    /// ([`replay_scheduler`]), or this one if none did.
    fn for_replay(&self, review_logs: &[ReviewLog]) -> Box<dyn SrsScheduler> {
        replay_scheduler(review_logs).unwrap_or_else(|| {
            get_scheduler_from_string(self.get_scheduler_name()).expect("registered")
        })
    }

    /// Recomputes each card's memory state from its log and gives it a new due date.
    ///
    /// Each card is replayed by the scheduler that rated its latest review (see
    /// [`Self::for_replay`]), so a read-only card keeps its read schedule.
    ///
    /// Each card is replayed with its own settings from `configs`, which hold the steps of its
    /// [preset](crate::config::QueuePreset), and placed with the top-level ones.
    ///
    /// Cards in `pinned` keep their due date: they were moved since their last review (see
    /// `pinned_card_ids` in `api::review`). Their memory state is still
    /// recomputed, and the other cards are placed around them.
    ///
    /// The other cards are placed one at a time, earliest due first, and each placement sees the
    /// due dates already given to the cards before it. That is what spreads the workload and
    /// keeps siblings apart, so the result depends on the order.
    async fn reschedule(
        &self,
        db: &SqlitePool,
        configs: &CardConfigs<'_>,
        mut cards_with_review_logs: Vec<(Card, Vec<ReviewLog>)>,
        pinned: &HashSet<CardId>,
        at: DateTime<Utc>,
    ) -> Result<(), Error> {
        // A card with no log at all has nothing to replay, and `compute_memory_state` asserts a
        // non-empty log.
        cards_with_review_logs.retain(|(_card, review_logs)| !review_logs.is_empty());

        // Recompute the memory state. The replay also yields the due date the scheduler itself
        // would assign after the latest review, which is the base that placement adjusts. Using
        // the stored `due` instead would keep whatever the card had before, which is exactly what
        // a reschedule is meant to replace, except for a pinned card.
        cards_with_review_logs.iter_mut().try_for_each(
            |(card, review_logs)| -> Result<(), Error> {
                let new_card = self.for_replay(review_logs).compute_memory_state(
                    configs.get(card.id),
                    review_logs.clone(),
                    card.desired_retention,
                )?;
                card.stability = new_card.stability;
                card.stability_fast = new_card.stability_fast;
                card.difficulty = new_card.difficulty;
                card.state = new_card.state;
                if !pinned.contains(&card.id) {
                    card.due = new_card.due;
                }
                card.updated_at = at;
                Ok(())
            },
        )?;
        // Pinned cards first, so that every placement already counts them on their days.
        cards_with_review_logs
            .sort_by_key(|(card, _)| (!pinned.contains(&card.id), card.due, card.id));

        let mut context = PlacementContext::load_all(db, at, configs.base().zone()).await?;
        // `ThreadRng` is not `Send`, and this future is held across awaits.
        let mut rng = StdRng::from_rng(&mut rand::rng());
        for (card, review_logs) in &mut cards_with_review_logs {
            if !pinned.contains(&card.id) {
                let candidates = self.for_replay(review_logs).due_candidates(
                    configs.get(card.id),
                    card,
                    review_logs,
                    at,
                );
                if !candidates.is_empty() {
                    card.due = context.place(configs.base(), card, &candidates, &mut rng);
                }
            }
            context.update(card);

            let _update_card_result = sqlx::query(
                r"UPDATE card SET due = ?, stability = ?, stability_fast = ?, difficulty = ?, state = ?, custom_data = ?, updated_at = ? WHERE id = ?",
            )
            .bind(card.due.timestamp())
            .bind(card.stability)
            .bind(card.stability_fast)
            .bind(card.difficulty)
            .bind(card.state)
            .bind(card.custom_data.clone())
            .bind(card.updated_at.timestamp())
            .bind(card.id)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        }
        Ok(())
    }

    /// The due dates `card` may be given instead of the `card.due` this scheduler proposed for
    /// it, earliest first. [`placement`] chooses among them to account for easy days, load
    /// balancing and siblings.
    ///
    /// Returns an empty list if the card must keep `card.due`, for example because it is in a
    /// learning step. `review_logs` must be ordered like for
    /// [`SrsScheduler::compute_memory_state`] and end with the review that produced `card`.
    fn due_candidates(
        &self,
        config: &SparesExternalConfig,
        card: &Card,
        review_logs: &[ReviewLog],
        at: DateTime<Utc>,
    ) -> Vec<DateTime<Utc>>;

    /// Replays a card's log to reconstruct the memory state it should currently have.
    ///
    /// `review_logs` must be ordered by `reviewed_at ASC, id ASC` and must include every replayed
    /// [`ReviewLogKind`], not just reviews: a [`ReviewLogKind::Forget`] row is what tells the
    /// replay to start over, and dropping it would reconstruct the state the card would have had
    /// if it had never been forgotten. Rows that are not replayed, such as
    /// [`ReviewLogKind::Cram`], are skipped.
    ///
    /// `desired_retention` is the card's current desired retention. It does not affect the
    /// memory state, but it does decide the due date of the returned card.
    fn compute_memory_state(
        &self,
        config: &SparesExternalConfig,
        review_logs: Vec<ReviewLog>,
        desired_retention: f64,
    ) -> Result<Card, Error> {
        assert!(
            !review_logs.is_empty(),
            "no review logs to compute memory state from"
        );
        Ok(self
            .memory_state_history(config, review_logs, desired_retention)?
            .pop()
            .expect("one card per review log"))
    }

    /// Like [`SrsScheduler::compute_memory_state`], but returns the card as it stood after each
    /// row of `review_logs`, in the same order. The last element is what
    /// [`SrsScheduler::compute_memory_state`] returns. After a row that is not replayed, the card
    /// is as it was after the row before. Another scheduler's reviews are not replayed, so a card
    /// with none of this scheduler's reviews replays to a new card.
    ///
    /// The replay uses the current `config`, so after the scheduler's parameters change these
    /// can differ from what the card actually had at the time.
    fn memory_state_history(
        &self,
        config: &SparesExternalConfig,
        review_logs: Vec<ReviewLog>,
        desired_retention: f64,
    ) -> Result<Vec<Card>, Error> {
        let Some(first_review_log) = review_logs.first() else {
            return Ok(Vec::new());
        };
        // Seeded from the first entry whatever its kind, so that a card forgotten before it was
        // ever reviewed replays to a card created at that instant rather than at the epoch.
        let mut card = Card {
            desired_retention,
            ..Card::new(first_review_log.reviewed_at)
        };
        let mut history = Vec::with_capacity(review_logs.len());
        let mut previous_review_logs: Vec<ReviewLog> = Vec::new();
        for review_log in review_logs {
            match review_log.kind {
                ReviewLogKind::Forget => {
                    // Mirrors `api::card::forget_card`, which resets stability, difficulty, state
                    // and due but leaves `desired_retention` and `custom_data` alone.
                    card = Card {
                        desired_retention: card.desired_retention,
                        custom_data: card.custom_data,
                        ..Card::new(review_log.reviewed_at)
                    };
                    // A forget also severs the elapsed-time chain: the next review is a first
                    // review, not a lapse continuation, so it must not see a review the user has
                    // explicitly discarded.
                    //
                    // This is currently defensive rather than observable: FSRS reaches
                    // `card_to_fsrs_card` with `state = New` here and its new-card branch ignores
                    // `last_review` entirely. It is kept because it is what the log actually
                    // means, and a scheduler that does consult the previous review would
                    // otherwise silently compute intervals across the forget.
                    previous_review_logs.clear();
                }
                // Another scheduler's review is not replayed: its ratings mean something else. It
                // stays in the reviews handed to this one, which may look at it, as `read` does to
                // start its intervals over after FSRS reviews.
                ReviewLogKind::Review if review_log.scheduler_name != self.get_scheduler_name() => {
                    previous_review_logs.push(review_log);
                    history.push(card.clone());
                    continue;
                }
                ReviewLogKind::Review => {
                    let rating = review_log.rating.ok_or_else(|| {
                        Error::Library(LibraryError::Scheduler(SchedulerErrorKind::InvalidInput(
                            format!(
                                "review log {} has kind = Review but no rating",
                                review_log.id
                            ),
                        )))
                    })?;
                    let recall_duration =
                        Duration::new(review_log.recall_duration.unwrap_or(0), 0).unwrap();
                    let rate_duration =
                        Duration::new(review_log.rate_duration.unwrap_or(0), 0).unwrap();
                    let (new_card, new_review_log) = self.schedule(
                        config,
                        &card,
                        &previous_review_logs,
                        rating,
                        review_log.reviewed_at,
                        recall_duration,
                        rate_duration,
                    )?;
                    card = new_card;
                    previous_review_logs.push(new_review_log);
                }
                // Recorded for statistics only. Not even `previous_review_logs` grow: the next
                // review's elapsed time is measured from the last real review, as cramming a card
                // the night before must not make it look like it was just reviewed.
                // A postponement or advance, likewise: the next review is measured from the last
                // real one.
                ReviewLogKind::Cram | ReviewLogKind::Reschedule => {}
            }
            history.push(card.clone());
        }
        Ok(history)
    }
}

/// The review logs that still bear on a card's current memory state: everything after the most
/// recent [`ReviewLogKind::Forget`] marker, or the whole slice if the card was never forgotten.
///
/// `review_logs` must be ordered by `reviewed_at ASC, id ASC`. The `id` tie-break matters because
/// a forget and a review can land in the same second.
///
/// Use this wherever an interval is derived from the log (elapsed time, the anchor for a new due
/// date, the `review_logs` handed to [`SrsScheduler::schedule`]). Do *not* use it when
/// feeding [`SrsScheduler::compute_memory_state`], which needs the forget markers themselves.
///
/// `review_logs` must hold replayed rows only, as `fetch_review_logs_for_replay` returns them:
/// otherwise a [`ReviewLogKind::Cram`] could be taken for the card's latest review.
pub fn effective_review_logs(review_logs: &[ReviewLog]) -> &[ReviewLog] {
    match review_logs
        .iter()
        .rposition(|review_log| review_log.kind == ReviewLogKind::Forget)
    {
        Some(index) => &review_logs[index + 1..],
        None => review_logs,
    }
}

fn get_all_schedulers() -> Vec<fn() -> Box<dyn SrsScheduler>> {
    // NOTE: Add scheduler here. The first is the default. Schedulers are selected by name: the
    // CLI's `--scheduler-name` (or `SPARES_SCHEDULER`), and the web app's Settings page.
    let all_schedulers: Vec<fn() -> Box<dyn SrsScheduler>> =
        vec![|| Box::<fsrs::Fsrs>::default(), || {
            Box::<read::Read>::default()
        }];
    all_schedulers
}

/// SQL for the retrievability of the card `c` under the scheduler that last reviewed it (the
/// default scheduler if none did), or NULL if that scheduler has no forgetting curve. `elapsed` is
/// passed on to [`SrsScheduler::retrievability_sql`].
pub(crate) fn card_retrievability_sql(config: &SparesExternalConfig, elapsed: &str) -> String {
    let whens = all_schedulers()
        .into_iter()
        .filter_map(|scheduler| {
            let sql = scheduler.retrievability_sql(config, elapsed)?;
            Some(format!(
                "WHEN '{}' THEN {sql}",
                scheduler.get_scheduler_name().replace('\'', "''"),
            ))
        })
        .join(" ");
    if whens.is_empty() {
        return "NULL".to_string();
    }
    // Crams are not reviews: they leave the card's schedule alone.
    format!(
        "(CASE COALESCE((SELECT rl.scheduler_name FROM review_log rl WHERE rl.card_id = c.id \
         AND rl.kind = {} ORDER BY rl.reviewed_at DESC, rl.id DESC LIMIT 1), '{}') {whens} END)",
        ReviewLogKind::Review as u8,
        get_default_scheduler_name().replace('\'', "''"),
    )
}

/// The ids of every scheduler's states with one of `roles`, sorted. See
/// [`SrsScheduler::get_states`].
pub(crate) fn states_with_role(roles: &[StateRole]) -> Vec<StateId> {
    all_states()
        .iter()
        .filter(|state| roles.contains(&state.role))
        .map(|state| state.id)
        .sorted()
        .dedup()
        .collect()
}

/// [`states_with_role`] among `schedulers` only.
fn states_in(schedulers: &[Box<dyn SrsScheduler>], roles: &[StateRole]) -> Vec<StateId> {
    schedulers
        .iter()
        .flat_map(|scheduler| scheduler.get_states())
        .filter(|state| roles.contains(&state.role))
        .map(|state| state.id)
        .sorted()
        .dedup()
        .collect()
}

/// [`states_with_role`] as a comma separated list, for SQL's `c.state IN (...)`. Empty if no
/// state has the roles, which SQLite accepts and matches nothing.
pub(crate) fn state_ids_sql(roles: &[StateRole]) -> String {
    states_with_role(roles).iter().join(", ")
}

/// The states of cards in their learning or relearning steps, which come back the same day.
pub(crate) fn step_states() -> Vec<StateId> {
    states_with_role(&[StateRole::Learning, StateRole::Relearning])
}

/// The role of the state `id` in whichever scheduler has it, or `None` if none does. Every
/// scheduler with the state gives it the same role. See [`SrsScheduler::get_states`].
pub(crate) fn state_role(id: StateId) -> Option<StateRole> {
    all_states()
        .iter()
        .find(|state| state.id == id)
        .map(|state| state.role)
}

/// Every scheduler's [`SrsScheduler::get_states`], the default scheduler's first, so an id or name
/// two schedulers share is found as the default's. Read once, since the schedulers are fixed.
pub(crate) fn all_states() -> &'static [CardState] {
    static STATES: OnceLock<Vec<CardState>> = OnceLock::new();
    STATES.get_or_init(|| {
        all_schedulers()
            .iter()
            .flat_map(|scheduler| scheduler.get_states())
            .collect()
    })
}

/// Every scheduler, the default first.
pub(crate) fn all_schedulers() -> Vec<Box<dyn SrsScheduler>> {
    get_all_schedulers()
        .into_iter()
        .map(|scheduler| scheduler())
        .collect()
}

/// The names of the schedulers a review session can use, the default first. The others, like
/// `read`, rate only the cards that ask for them (see [`SrsScheduler::rates_sessions`]).
pub fn scheduler_names() -> Vec<&'static str> {
    get_all_schedulers()
        .iter()
        .map(|scheduler| scheduler())
        .filter(|scheduler| scheduler.rates_sessions())
        .map(|scheduler| scheduler.get_scheduler_name())
        .collect()
}

/// The scheduler that rated the latest review in `review_logs` since the card was last
/// forgotten, which replay gives the card's history to, or `None` if there is none or no
/// scheduler has its name.
///
/// Each scheduler replays its own reviews only (see [`SrsScheduler::memory_state_history`]), so
/// a card that was read-only and is rated with FSRS again, or the other way round, is replayed by
/// the scheduler that gave it its current due date.
pub(crate) fn replay_scheduler(review_logs: &[ReviewLog]) -> Option<Box<dyn SrsScheduler>> {
    let name = &effective_review_logs(review_logs)
        .iter()
        .rfind(|review_log| review_log.is_review())?
        .scheduler_name;
    get_scheduler_from_string(name).ok()
}

/// The scheduler to attribute an action to when no review log names one, such as forgetting a
/// card that has never been reviewed.
pub fn get_default_scheduler_name() -> &'static str {
    get_all_schedulers()[0]().get_scheduler_name()
}

pub fn get_scheduler_from_string(scheduler_str: &str) -> Result<Box<dyn SrsScheduler>, Error> {
    let all_schedulers = get_all_schedulers();
    let matching_schedulers: Vec<fn() -> Box<dyn SrsScheduler>> = all_schedulers
        .into_iter()
        .filter(|p| scheduler_str == p().get_scheduler_name())
        .collect();
    if matching_schedulers.is_empty() {
        return Err(Error::Library(LibraryError::Scheduler(
            SchedulerErrorKind::NotFound(scheduler_str.to_string()),
        )));
    }
    Ok(matching_schedulers[0]())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use itertools::Itertools;
    use serde_json::Map;

    use super::*;
    use crate::config::LeechConfig;
    use crate::model::DEFAULT_DESIRED_RETENTION;
    use crate::model::NEW_CARD_STATE;

    #[test]
    fn test_schedulers_validation() {
        let all_schedulers = get_all_schedulers();
        assert!(!all_schedulers.is_empty(), "no schedulers registered");
        let mut all_scheduler_names = Vec::new();
        for scheduler_fn in all_schedulers {
            let scheduler = scheduler_fn();
            all_scheduler_names.push(scheduler.get_scheduler_name());
        }
        assert_eq!(
            all_scheduler_names.len(),
            all_scheduler_names.iter().unique().count()
        );
        check_states(&super::all_schedulers()).unwrap();
    }

    /// Whether every scheduler starts cards in [`NEW_CARD_STATE`] as [`StateRole::New`], lists
    /// each id once, and gives an id the same role as every other scheduler that has it.
    fn check_states(schedulers: &[Box<dyn SrsScheduler>]) -> Result<(), String> {
        let mut roles: HashMap<StateId, (&str, StateRole)> = HashMap::new();
        for scheduler in schedulers {
            let name = scheduler.get_scheduler_name();
            let states = scheduler.get_states();
            if !states
                .iter()
                .any(|state| state.id == NEW_CARD_STATE && state.role == StateRole::New)
            {
                return Err(format!("`{name}` has no new state {NEW_CARD_STATE}"));
            }
            if states.iter().map(|state| state.id).unique().count() != states.len() {
                return Err(format!("`{name}` lists a state id twice"));
            }
            for state in states {
                let (other, role) = *roles.entry(state.id).or_insert((name, state.role));
                if role != state.role {
                    return Err(format!(
                        "state {} is {role:?} in `{other}` but {:?} in `{name}`",
                        state.id, state.role
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn schedulers_may_not_give_a_state_id_different_roles() {
        let mastered = || CardState {
            id: 4,
            name: "Mastered".to_string(),
            role: StateRole::Review,
        };
        let with_mastered: Box<dyn SrsScheduler> = Box::new(PassFail {
            extra_state: Some(mastered()),
        });
        check_states(&[scheduler(), with_mastered]).unwrap();

        let clashing: Box<dyn SrsScheduler> = Box::new(PassFail {
            extra_state: Some(CardState {
                id: 1,
                ..mastered()
            }),
        });
        assert_eq!(
            check_states(&[scheduler(), clashing]),
            Err("state 1 is Learning in `fsrs` but Review in `pass_fail`".to_string())
        );
    }

    fn scheduler() -> Box<dyn SrsScheduler> {
        get_scheduler_from_string("fsrs").unwrap()
    }

    fn at(day: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000 + day * 86_400, 0).unwrap()
    }

    fn review_at(day: i64, rating: RatingId) -> ReviewLog {
        ReviewLog {
            id: day,
            card_id: Some(1),
            reviewed_at: at(day),
            kind: ReviewLogKind::Review,
            rating: Some(rating),
            tag_id: None,
            scheduler_name: "fsrs".to_string(),
            scheduled_time: Some(86_400),
            recall_duration: Some(5),
            rate_duration: Some(2),
            previous_state: NEW_CARD_STATE,
            custom_data: Value::Object(Map::new()),
        }
    }

    fn forget_at(day: i64) -> ReviewLog {
        ReviewLog {
            id: day,
            card_id: Some(1),
            reviewed_at: at(day),
            kind: ReviewLogKind::Forget,
            rating: None,
            tag_id: None,
            scheduler_name: "fsrs".to_string(),
            scheduled_time: None,
            recall_duration: None,
            rate_duration: None,
            previous_state: 2,
            custom_data: Value::Object(Map::new()),
        }
    }

    /// A scheduler whose only ratings are Fail (id 0) and Pass (id 1). Only its ratings and
    /// states are used. Its states are FSRS's, and `extra_state` if any, in place of FSRS's with
    /// its id.
    #[derive(Default)]
    struct PassFail {
        extra_state: Option<CardState>,
    }

    #[async_trait]
    impl SrsScheduler for PassFail {
        fn get_scheduler_name(&self) -> &'static str {
            "pass_fail"
        }

        fn get_ratings(&self) -> Vec<Rating> {
            ["Fail", "Pass"]
                .into_iter()
                .zip(0..)
                .map(|(description, id)| Rating {
                    id,
                    description: description.to_string(),
                })
                .collect()
        }

        fn get_states(&self) -> Vec<CardState> {
            let mut states = fsrs::Fsrs.get_states();
            if let Some(extra) = &self.extra_state {
                states.retain(|state| state.id != extra.id);
                states.push(extra.clone());
            }
            states
        }

        fn generate_review_history(
            &self,
            _num_siblings: u32,
            _num_reviews: u32,
            _first_review_date: DateTime<Utc>,
            _rng: &mut ThreadRng,
        ) -> Vec<Vec<(RatingSubmission, DateTime<Utc>)>> {
            unimplemented!()
        }

        fn schedule(
            &self,
            _config: &SparesExternalConfig,
            _card: &Card,
            _review_logs: &[ReviewLog],
            _rating: RatingId,
            _reviewed_at: DateTime<Utc>,
            _recall_duration: Duration,
            _rate_duration: Duration,
        ) -> Result<(Card, ReviewLog), Error> {
            unimplemented!()
        }

        fn filtered_tag_schedule(
            &self,
            _filtered_tag_scheduler_data: Option<&Value>,
            _card: &Card,
            _rating: RatingId,
            _reviewed_at: DateTime<Utc>,
            _recall_duration: Duration,
        ) -> Result<Option<Value>, Error> {
            unimplemented!()
        }

        async fn get_advance_safe_count(
            &self,
            _db: &SqlitePool,
            _requested_date: DateTime<Utc>,
        ) -> Result<u32, Error> {
            unimplemented!()
        }

        async fn get_postpone_safe_count(
            &self,
            _db: &SqlitePool,
            _requested_date: DateTime<Utc>,
        ) -> Result<u32, Error> {
            unimplemented!()
        }

        async fn advance(
            &self,
            _db: &SqlitePool,
            _config: &SparesExternalConfig,
            _count: u32,
            _query: Option<String>,
            _requested_date: DateTime<Utc>,
        ) -> Result<MoveCardsResult, Error> {
            unimplemented!()
        }

        async fn postpone(
            &self,
            _db: &SqlitePool,
            _config: &SparesExternalConfig,
            _count: u32,
            _query: Option<String>,
            _requested_date: DateTime<Utc>,
        ) -> Result<MoveCardsResult, Error> {
            unimplemented!()
        }

        fn due_candidates(
            &self,
            _config: &SparesExternalConfig,
            _card: &Card,
            _review_logs: &[ReviewLog],
            _at: DateTime<Utc>,
        ) -> Vec<DateTime<Utc>> {
            unimplemented!()
        }
    }

    #[test]
    fn failing_ratings_are_the_ones_is_pass_rejects() {
        assert_eq!(scheduler().failing_ratings(), vec![1], "FSRS's Again");
        assert_eq!(PassFail::default().failing_ratings(), vec![0]);
    }

    #[sqlx::test]
    async fn lapses_count_failing_ratings_of_the_scheduler_that_rated(pool: SqlitePool) {
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        exec("INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (1, '', 0, 0, '{}', 1, -1)").await;
        sqlx::query(
            r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
               desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast) VALUES (1, 1, 1, 1, 0, 1, 5, 0.9, ?, '{}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)"#,
        )
        .bind(review_state())
        .execute(&pool)
        .await
        .unwrap();
        let threshold = LeechConfig::default().lapses_threshold;
        // Failed `threshold - 1` times in review under `pass_fail`, then once under FSRS. Failing
        // in relearning and passing are not lapses, and a rating is judged by the scheduler that
        // gave it: 1 is FSRS's Again but `pass_fail`'s Pass, and 0 is `pass_fail`'s Fail but no
        // rating of FSRS.
        let reviews = std::iter::repeat_n(("pass_fail", 0, review_state()), threshold as usize - 1)
            .chain([
                ("fsrs", 1, review_state()),
                ("pass_fail", 0, relearning_state()),
                ("pass_fail", 1, review_state()),
                ("fsrs", 0, review_state()),
            ]);
        for (i, (scheduler_name, rating, previous_state)) in (0_i64..).zip(reviews) {
            sqlx::query(
                "INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (1, ?, ?, ?, ?, ?, '{}', -1)",
            )
            .bind(i)
            .bind(ReviewLogKind::Review)
            .bind(rating)
            .bind(scheduler_name)
            .bind(previous_state)
            .execute(&pool)
            .await
            .unwrap();
        }

        let lapse = lapse_sql_for("rl", &[Box::new(PassFail::default()), scheduler()]);
        assert_eq!(
            count_lapses(&mut pool.acquire().await.unwrap(), 1, &lapse)
                .await
                .unwrap(),
            threshold
        );
        let leeches = cards_with_lapses(&pool, &lapse, threshold).await.unwrap();
        assert_eq!(
            leeches.iter().map(|card| card.id).collect::<Vec<_>>(),
            vec![1]
        );
        assert!(
            cards_with_lapses(&pool, &lapse, threshold + 1)
                .await
                .unwrap()
                .is_empty()
        );
        // Without `pass_fail`, only the FSRS lapse counts.
        assert_eq!(
            count_lapses(&mut pool.acquire().await.unwrap(), 1, &lapse_sql("rl"))
                .await
                .unwrap(),
            1
        );
    }

    #[test]
    fn compute_memory_state_forget_resets_memory() {
        let scheduler = scheduler();
        let reviewed = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![review_at(0, 3), review_at(1, 3), review_at(2, 4)],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert!(reviewed.stability > 0.0, "precondition: card was learned");

        let forgotten = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![
                    review_at(0, 3),
                    review_at(1, 3),
                    review_at(2, 4),
                    forget_at(3),
                ],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(forgotten.stability, 0.0);
        assert_eq!(forgotten.difficulty, 0.0);
        assert_eq!(forgotten.state, NEW_CARD_STATE);
        assert_eq!(forgotten.due, at(3));
    }

    #[test]
    fn compute_memory_state_review_after_forget_starts_fresh() {
        let scheduler = scheduler();
        // A card with history, forgotten, then reviewed once.
        let after_forget = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![
                    review_at(0, 3),
                    review_at(1, 3),
                    review_at(2, 4),
                    forget_at(3),
                    review_at(4, 3),
                ],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        // The same single review against a card that never had any history.
        let from_scratch = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![review_at(4, 3)],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(after_forget.stability, from_scratch.stability);
        assert_eq!(after_forget.difficulty, from_scratch.difficulty);
        assert_eq!(after_forget.state, from_scratch.state);
        assert_eq!(after_forget.due, from_scratch.due);
    }

    #[test]
    fn compute_memory_state_forget_ignores_gap_to_discarded_reviews() {
        let scheduler = scheduler();
        // The forget and the next review are 37 days apart. Replay must not treat that as a long
        // interval on the pre-forget history.
        //
        // NOTE: this does not by itself pin `previous_review_log = None` in the fold. FSRS reaches
        // its new-card branch here, which ignores `last_review`, so that reset is not observable
        // through this scheduler. What this does pin is that the pre-forget reviews contribute
        // nothing to the resulting interval.
        let after_forget = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![
                    review_at(0, 3),
                    review_at(1, 3),
                    review_at(2, 4),
                    forget_at(3),
                    review_at(40, 3),
                ],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        let from_scratch = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![review_at(40, 3)],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(
            after_forget.due, from_scratch.due,
            "a review after a forget must be scheduled as a first review"
        );
    }

    #[test]
    fn compute_memory_state_forget_only() {
        let scheduler = scheduler();
        // A card forgotten before it was ever reviewed: the fold is seeded from the marker, so the
        // card is created at that instant rather than at the epoch.
        let card = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                vec![forget_at(7)],
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(card.stability, 0.0);
        assert_eq!(card.state, NEW_CARD_STATE);
        assert_eq!(card.due, at(7));
    }

    #[test]
    fn compute_memory_state_rejects_review_without_rating() {
        let scheduler = scheduler();
        let mut broken = review_at(0, 3);
        broken.rating = None;
        assert!(
            scheduler
                .compute_memory_state(
                    &SparesExternalConfig::default(),
                    vec![broken],
                    DEFAULT_DESIRED_RETENTION
                )
                .is_err()
        );
    }

    fn cram_at(day: i64, rating: RatingId) -> ReviewLog {
        ReviewLog {
            kind: ReviewLogKind::Cram,
            scheduled_time: None,
            tag_id: Some(1),
            ..review_at(day, rating)
        }
    }

    #[test]
    fn crams_do_not_change_the_memory_state() {
        let scheduler = scheduler();
        let config = SparesExternalConfig::default();
        let reviews = vec![review_at(0, 3), review_at(10, 3)];
        // Crammed the day before the second review, rated Again then Good. Were the crams
        // replayed, the Again would be a lapse, and the review a day after it a short interval.
        let with_crams = vec![
            review_at(0, 3),
            cram_at(9, 1),
            cram_at(9, 3),
            review_at(10, 3),
        ];
        let expected = scheduler
            .compute_memory_state(&config, reviews, DEFAULT_DESIRED_RETENTION)
            .unwrap();
        let history = scheduler
            .memory_state_history(&config, with_crams, DEFAULT_DESIRED_RETENTION)
            .unwrap();
        let memory = |card: &Card| (card.stability, card.difficulty, card.state, card.due);
        assert_eq!(history.len(), 4, "one card per row, crams included");
        assert_eq!(
            memory(&history[1]),
            memory(&history[0]),
            "a cram leaves the card as it was"
        );
        assert_eq!(memory(&history[2]), memory(&history[0]));
        assert_eq!(memory(history.last().unwrap()), memory(&expected));
    }

    #[test]
    fn memory_state_history_has_one_card_per_log_ending_in_memory_state() {
        let scheduler = scheduler();
        let logs = vec![
            review_at(0, 3),
            review_at(1, 3),
            forget_at(2),
            review_at(3, 4),
        ];
        let history = scheduler
            .memory_state_history(
                &SparesExternalConfig::default(),
                logs.clone(),
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        assert_eq!(history.len(), logs.len());
        assert!(history[1].stability > 0.0, "learned before the forget");
        assert_eq!(history[2].stability, 0.0, "the forget resets memory");
        assert_eq!(history[2].state, NEW_CARD_STATE);

        let current = scheduler
            .compute_memory_state(
                &SparesExternalConfig::default(),
                logs,
                DEFAULT_DESIRED_RETENTION,
            )
            .unwrap();
        let last = history.last().unwrap();
        assert_eq!(last.stability, current.stability);
        assert_eq!(last.difficulty, current.difficulty);
        assert_eq!(last.due, current.due);

        assert!(
            scheduler
                .memory_state_history(
                    &SparesExternalConfig::default(),
                    Vec::new(),
                    DEFAULT_DESIRED_RETENTION
                )
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn effective_review_logs_without_forget_is_everything() {
        let logs = vec![review_at(0, 3), review_at(1, 3)];
        assert_eq!(effective_review_logs(&logs).len(), 2);
        assert!(
            effective_review_logs(&[]).is_empty(),
            "no logs means no effective logs"
        );
    }

    #[test]
    fn effective_review_logs_drops_everything_up_to_the_last_forget() {
        let logs = vec![
            review_at(0, 3),
            forget_at(1),
            review_at(2, 3),
            forget_at(3),
            review_at(4, 3),
            review_at(5, 3),
        ];
        let effective = effective_review_logs(&logs);
        assert_eq!(effective.len(), 2, "only the reviews after the last forget");
        assert_eq!(effective[0].reviewed_at, at(4));

        // A trailing forget leaves nothing effective at all.
        let logs = vec![review_at(0, 3), forget_at(1)];
        assert!(
            effective_review_logs(&logs).is_empty(),
            "a trailing forget leaves nothing"
        );

        // Consecutive forgets behave like one.
        let logs = vec![review_at(0, 3), forget_at(1), forget_at(2)];
        assert!(
            effective_review_logs(&logs).is_empty(),
            "consecutive forgets act as one"
        );
    }
}
