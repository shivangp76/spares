//! The `read` scheduler, for the cards of a [read-only](crate::config::QueuePreset::read_only)
//! preset: cards that are seen now and then, not recalled.
//!
//! It has one rating, Seen, and one state besides new, `Read`, with the role of a review. Each
//! time a card is seen it comes back after a longer interval, from the preset's
//! [`ReadSchedule`](crate::config::ReadSchedule), whatever was remembered. So it has no memory
//! state and no forgetting curve: a read card's stability and difficulty are 0, and its
//! retrievability is unknown.
//!
//! Review rates a card with it, whatever scheduler the session uses, when the card's preset is
//! read-only (see `rate_card_on` in `api::review`), and replay uses it for a card whose latest
//! review it rated (see [`replay_scheduler`](super::replay_scheduler)). Its reviews are kept apart
//! from the recall of other schedulers: Seen is never a lapse ([`SrsScheduler::is_pass`]), and
//! statistics of recall leave its reviews out ([`SrsScheduler::measures_recall`]).

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use rand::RngExt;
use rand::rngs::ThreadRng;
use serde_json::Map;
use serde_json::Value;
use sqlx::SqlitePool;

use crate::Error;
use crate::LibraryError;
use crate::SchedulerErrorKind;
use crate::config::SparesExternalConfig;
use crate::model::Card;
use crate::model::NEW_CARD_STATE;
use crate::model::RatingId;
use crate::model::ReviewLog;
use crate::model::ReviewLogKind;
use crate::model::StateId;
use crate::schedulers::MoveCardsResult;
use crate::schedulers::SrsScheduler;
use crate::schedulers::effective_review_logs;
use crate::schema::review::CardState;
use crate::schema::review::Rating;
use crate::schema::review::RatingSubmission;
use crate::schema::review::StateRole;

/// The name review logs know the scheduler by.
pub(crate) const SCHEDULER_NAME: &str = "read";

/// The state of a card that was seen. Its own id, so that `c.state=read` finds read cards apart
/// from FSRS's reviews.
pub(crate) const READ_STATE: StateId = 4;

/// The one rating.
pub(crate) const SEEN: RatingId = 1;

#[derive(Debug, Default)]
pub struct Read;

impl Read {
    /// How many times in a row the card was seen just before this review, since it last became
    /// read-only: the reviews this scheduler rated at the end of `review_logs`, after any other
    /// scheduler's.
    fn seen_before(review_logs: &[ReviewLog]) -> usize {
        effective_review_logs(review_logs)
            .iter()
            .rev()
            .filter(|review_log| review_log.is_review())
            .take_while(|review_log| review_log.scheduler_name == SCHEDULER_NAME)
            .count()
    }

    fn cannot_move() -> Error {
        Error::Library(LibraryError::Scheduler(SchedulerErrorKind::InvalidInput(
            "the `read` scheduler only rates read-only cards: postpone or advance cards with the \
             session's scheduler"
                .to_string(),
        )))
    }
}

#[async_trait]
impl SrsScheduler for Read {
    fn get_scheduler_name(&self) -> &'static str {
        SCHEDULER_NAME
    }

    fn get_ratings(&self) -> Vec<Rating> {
        vec![Rating {
            id: SEEN,
            description: "Seen".to_string(),
        }]
    }

    fn get_states(&self) -> Vec<CardState> {
        vec![
            CardState {
                id: NEW_CARD_STATE,
                name: "New".to_string(),
                role: StateRole::New,
            },
            CardState {
                id: READ_STATE,
                name: "Read".to_string(),
                role: StateRole::Review,
            },
        ]
    }

    /// Seen only says the card was shown, not that it was remembered: never a lapse.
    fn is_pass(&self, _rating: RatingId) -> bool {
        true
    }

    fn measures_recall(&self) -> bool {
        false
    }

    fn generate_review_history(
        &self,
        num_siblings: u32,
        num_reviews: u32,
        first_review_date: DateTime<Utc>,
        rng: &mut ThreadRng,
    ) -> Vec<Vec<(RatingSubmission, DateTime<Utc>)>> {
        let config = SparesExternalConfig::default();
        (1..=num_siblings)
            .map(|card_id| {
                let mut card = Card::new(first_review_date);
                let mut review_logs: Vec<ReviewLog> = Vec::new();
                let mut history = Vec::new();
                for _ in 0..num_reviews {
                    let reviewed_at = review_logs.last().map_or(first_review_date, |_| card.due);
                    let (next, review_log) = self
                        .schedule(
                            &config,
                            &card,
                            &review_logs,
                            SEEN,
                            reviewed_at,
                            Duration::seconds(rng.random_range(5..=60)),
                            Duration::seconds(1),
                        )
                        .expect("Seen is this scheduler's rating");
                    history.push((
                        RatingSubmission {
                            card_id: i64::from(card_id),
                            rating: SEEN,
                            recall_duration: Duration::seconds(
                                review_log.recall_duration.unwrap_or(0),
                            ),
                            rate_duration: Duration::seconds(review_log.rate_duration.unwrap_or(0)),
                            tag_id: None,
                        },
                        reviewed_at,
                    ));
                    review_logs.push(review_log);
                    card = next;
                }
                history
            })
            .collect()
    }

    /// Gives `card` the next interval of its schedule, whatever `rating` was sent: the read
    /// schedule of `config`, or the default one for a card no longer in a read-only preset whose
    /// history is replayed.
    fn schedule(
        &self,
        config: &SparesExternalConfig,
        card: &Card,
        review_logs: &[ReviewLog],
        _rating: RatingId,
        reviewed_at: DateTime<Utc>,
        recall_duration: Duration,
        rate_duration: Duration,
    ) -> Result<(Card, ReviewLog), Error> {
        let interval = config
            .read_schedule
            .unwrap_or_default()
            .interval(Self::seen_before(review_logs));
        let new_card = Card {
            updated_at: reviewed_at,
            due: reviewed_at + interval,
            stability: 0.0,
            stability_fast: 0.0,
            difficulty: 0.0,
            state: READ_STATE,
            ..card.clone()
        };
        let review_log = ReviewLog {
            id: 1,
            card_id: Some(card.id),
            reviewed_at,
            kind: ReviewLogKind::Review,
            rating: Some(SEEN),
            tag_id: None,
            scheduler_name: SCHEDULER_NAME.to_string(),
            scheduled_time: Some(interval.num_seconds()),
            recall_duration: Some(recall_duration.num_seconds()),
            rate_duration: Some(rate_duration.num_seconds()),
            previous_state: card.state,
            custom_data: Value::Object(Map::new()),
        };
        Ok((new_card, review_log))
    }

    /// Seeing a card once is all a filtered tag can ask of it.
    fn filtered_tag_schedule(
        &self,
        _filtered_tag_scheduler_data: Option<&Value>,
        _card: &Card,
        _rating: RatingId,
        _reviewed_at: DateTime<Utc>,
        _recall_duration: Duration,
    ) -> Result<Option<Value>, Error> {
        Ok(None)
    }

    async fn get_advance_safe_count(
        &self,
        _db: &SqlitePool,
        _requested_date: DateTime<Utc>,
    ) -> Result<u32, Error> {
        Ok(0)
    }

    async fn get_postpone_safe_count(
        &self,
        _db: &SqlitePool,
        _requested_date: DateTime<Utc>,
    ) -> Result<u32, Error> {
        Ok(0)
    }

    async fn advance(
        &self,
        _db: &SqlitePool,
        _config: &SparesExternalConfig,
        _count: u32,
        _query: Option<String>,
        _requested_date: DateTime<Utc>,
    ) -> Result<MoveCardsResult, Error> {
        Err(Self::cannot_move())
    }

    async fn postpone(
        &self,
        _db: &SqlitePool,
        _config: &SparesExternalConfig,
        _count: u32,
        _query: Option<String>,
        _requested_date: DateTime<Utc>,
    ) -> Result<MoveCardsResult, Error> {
        Err(Self::cannot_move())
    }

    /// A read card keeps the interval of its schedule: placement doesn't move it.
    fn due_candidates(
        &self,
        _config: &SparesExternalConfig,
        _card: &Card,
        _review_logs: &[ReviewLog],
        _at: DateTime<Utc>,
    ) -> Vec<DateTime<Utc>> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ReadSchedule;

    fn review(scheduler_name: &str, at: DateTime<Utc>) -> ReviewLog {
        ReviewLog {
            reviewed_at: at,
            kind: ReviewLogKind::Review,
            rating: Some(3),
            scheduler_name: scheduler_name.to_string(),
            ..ReviewLog::new()
        }
    }

    #[test]
    fn intervals_grow_to_the_maximum() {
        let schedule = ReadSchedule::default();
        let hours = (0..7)
            .map(|seen| schedule.interval(seen).num_hours())
            .collect::<Vec<_>>();
        assert_eq!(hours, [24, 60, 150, 375, 720, 720, 720]);
    }

    #[test]
    fn each_review_gives_the_next_interval() {
        let start = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let config = SparesExternalConfig::default();
        let mut card = Card {
            stability: 5.0,
            difficulty: 4.0,
            ..Card::new(start)
        };
        let mut logs = Vec::new();
        let mut intervals = Vec::new();
        for _ in 0..3 {
            let at = logs.last().map_or(start, |_: &ReviewLog| card.due);
            let (next, log) = Read
                .schedule(
                    &config,
                    &card,
                    &logs,
                    3,
                    at,
                    Duration::zero(),
                    Duration::zero(),
                )
                .unwrap();
            assert_eq!(next.state, READ_STATE);
            assert_eq!((next.stability, next.difficulty), (0.0, 0.0));
            assert_eq!(log.rating, Some(SEEN));
            intervals.push((next.due - at).num_hours());
            logs.push(log);
            card = next;
        }
        assert_eq!(intervals, [24, 60, 150]);
    }

    /// FSRS reviews before the card became read-only, or before it last did, don't count: it
    /// starts over at the first interval.
    #[test]
    fn only_the_latest_run_of_views_counts() {
        let at = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let logs = [
            review(SCHEDULER_NAME, at),
            review("fsrs", at),
            review("fsrs", at),
            review(SCHEDULER_NAME, at),
            review(SCHEDULER_NAME, at),
        ];
        assert_eq!(Read::seen_before(&logs), 2);
        assert_eq!(Read::seen_before(&logs[..3]), 0);
    }

    #[test]
    fn seen_is_never_a_lapse() {
        assert_eq!(Read.failing_ratings(), Vec::<RatingId>::new());
    }
}
