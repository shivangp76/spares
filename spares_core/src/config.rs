//! The settings ([`SparesExternalConfig`]): the collection's, kept in its database (see
//! [`crate::settings`]), with this machine's from `config.toml` over them; and where spares keeps
//! its files.
//!
//! # Directories
//!
//! Every directory is the current collection's (see [`crate::collection`]): on a host,
//! `users/<user_id>/` under `SPARES_ROOT` and `users/<user_id>/` under its cache root
//! (`~/.cache/spares`). Nothing is read from the environment, so two hosts on one machine (one for
//! testing, say) never share files as long as their roots differ.
//!
//! - [`get_data_dir`]: the collection's directory, with the database and raw note files
//! - [`get_config_dir`]: `config.toml` (this machine's settings) and the parser templates
//! - [`get_media_dir`]: images, audio and image occlusions
//! - [`get_cache_dir`]: what spares recreates: rendered files, raw card files, render hashes and
//!   sync's snapshots
//! - [`get_files_dir`]: rendered files, in the cache, which the host serves at `/files`, and API
//!   responses name files relative to
//!
//! A program that renders a note itself (vimtex compiling a LaTeX note, say) finds its PDF in the
//! files directory, `~/.cache/spares/users/<user_id>/files`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

use chrono::DateTime;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use chrono::Weekday;
use indexmap::IndexMap;
use serde::Deserialize;
use serde::Serialize;
use sqlx::SqlitePool;
use toml_edit::DocumentMut;

use crate::ALLOWED_F64_ERROR;
use crate::Error;
use crate::LibraryError;
use crate::api::statistics::local_time::Zone;
use crate::collection;
use crate::parsers::image_occlusion::ImageOcclusionConfig;
use crate::parsers::impls::markdown::MarkdownParserConfig;
use crate::parsers::overlapper::OverlapperConfig;
use crate::platform::is_file;
use crate::platform::read_to_string;
use crate::sync::SyncConfig;

/// True when running under a test harness. `cfg!(test)` alone is not enough: it only reflects
/// whether *this crate* was compiled in test mode. A dependent crate's test binary (e.g.
/// `spares_cli`'s tests) compiles `spares_core` as a normal, non-test dependency, so `cfg!(test)`
/// is `false` there even though real tests are running. `SPARES_TEST_MODE` lets such tests opt in
/// explicitly. Under tests, code that runs outside of a collection gets the directories under
/// `/tmp/spares` (see [`crate::collection`]).
pub fn is_test_mode() -> bool {
    cfg!(test) || std::env::var_os("SPARES_TEST_MODE").is_some()
}

/// The current collection's `config.toml` (this machine's settings) and parser templates.
pub fn get_config_dir() -> PathBuf {
    collection::paths().config.clone()
}

/// The current collection's cache: what spares recreates, such as rendered files, raw card files,
/// render hashes and sync's snapshots (see [`collection::CollectionPaths::cache`]).
pub fn get_cache_dir() -> PathBuf {
    collection::paths().cache.clone()
}

/// The directory the host serves at `/files`: the current collection's rendered files. Paths in
/// API responses are relative to it, so web clients can request them and local clients can
/// [resolve](resolve_in_files_dir) them. Never the data directory, which holds the database.
pub fn get_files_dir() -> PathBuf {
    collection::paths().files.clone()
}

/// The local path of a path from an API response. Paths outside the files directory are
/// already absolute and returned as is.
pub fn resolve_in_files_dir(path: &Path) -> PathBuf {
    get_files_dir().join(path)
}

/// The current collection's directory: its database, raw note files, and what doesn't belong in
/// another of its directories.
pub fn get_data_dir() -> PathBuf {
    collection::paths().root.clone()
}

/// Where the current collection's images, audio and image occlusions are.
pub fn get_media_dir() -> PathBuf {
    collection::paths().media.clone()
}

/// The host a command-line client talks to, and the device token it sends there (see `spares
/// login`). The CLI sets it at startup ([`set_host_client`]); [`host_client`] defaults to a host
/// on this machine at `127.0.0.1:8080`, without a token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostClient {
    /// Such as `http://127.0.0.1:8080`, without a trailing slash
    pub base_url: String,
    pub token: Option<String>,
}

impl Default for HostClient {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:8080".to_string(),
            token: None,
        }
    }
}

static HOST_CLIENT: std::sync::RwLock<Option<HostClient>> = std::sync::RwLock::new(None);

pub fn set_host_client(client: HostClient) {
    *HOST_CLIENT
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(client);
}

pub fn host_client() -> HostClient {
    HOST_CLIENT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

/// Which replica this host's copy of a collection is: `0` is the laptop, `1` the root of the sync
/// chain (the server), and a later replica takes the next unused number. It decides which form of
/// note id this copy writes (see [`crate::ids`]). It is kept outside the database, in the
/// collection's `config.toml` (`[sync] replica`), since a full sync copies the other replica's
/// database.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Replica(u8);

impl Replica {
    /// The largest replica number. Each replica owns one residue modulo [`crate::ids::ID_STEP`].
    pub const MAX: u8 = crate::ids::ID_STEP as u8 - 1;
    /// The laptop, whose note ids are the shortest (see [`crate::ids`]).
    pub const LAPTOP: Self = Self(0);
    /// The root of a collection's sync chain: the copy with no upstream.
    pub const ROOT: Self = Self(1);

    #[cfg(test)]
    pub(crate) const fn new_unchecked(number: u8) -> Self {
        Self(number)
    }

    pub const fn number(self) -> u8 {
        self.0
    }
}

impl std::str::FromStr for Replica {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.trim()
            .parse::<u8>()
            .ok()
            .filter(|n| *n <= Self::MAX)
            .map(Self)
            .ok_or_else(|| {
                format!(
                    "expected a replica number from 0 to {}, got `{s}`",
                    Self::MAX
                )
            })
    }
}

impl TryFrom<u8> for Replica {
    type Error = String;

    fn try_from(number: u8) -> Result<Self, Self::Error> {
        number.to_string().parse()
    }
}

#[cfg(test)]
tokio::task_local! {
    /// Lets a test act as another replica (for example the server in a sync test) for the code it
    /// runs inside [`with_test_replica`].
    static TEST_REPLICA: Replica;
}

/// Runs `f` as replica `replica`. Tests only.
#[cfg(test)]
pub(crate) async fn with_test_replica<F: std::future::Future>(replica: Replica, f: F) -> F::Output {
    TEST_REPLICA.scope(replica, f).await
}

/// Sets this browser's replica, or clears it with `None`. A browser is always a sync client.
#[cfg(target_family = "wasm")]
pub fn set_device_replica(replica: Option<Replica>) {
    collection::state().set_replica(replica);
}

/// The current collection's replica on this host. Tests that open no collection are replica `0`.
pub fn get_replica() -> Result<Replica, Error> {
    #[cfg(test)]
    if let Ok(replica) = TEST_REPLICA.try_with(|test| *test) {
        return Ok(replica);
    }
    if let Some(replica) = collection::state().replica() {
        return Ok(replica);
    }
    if is_test_mode() && collection::current().is_none() {
        return Ok(Replica(0));
    }
    Err(invalid_config(if cfg!(target_family = "wasm") {
        "this device has no replica yet".to_string()
    } else {
        "this collection has no replica number (`[sync] replica` in its config.toml)".to_string()
    }))
}

fn invalid_config(message: String) -> Error {
    Error::Library(LibraryError::InvalidConfig(message))
}

#[serde_with::serde_as]
#[derive(Debug, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct SparesInternalConfig {
    pub(crate) last_unburied: DateTime<Utc>,
    pub(crate) linked_notes_generated: bool,
}

impl Default for SparesInternalConfig {
    fn default() -> Self {
        Self {
            last_unburied: DateTime::<Utc>::MIN_UTC,
            linked_notes_generated: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct EasyDaysConfig {
    /// Mapping from days of the week to a percentage describing their workload.
    /// Between 0% (0.0) and 100% (1.0). For example, if this is 0.2, then 20% of cards will be scheduled on that day, relative to normal days (which are set to 1.0).
    ///
    /// Each percentage is relative to the rest. For example, if all days are set to 0.1, then each day will be treated normally, since 0.1/(0.1 * 7) = 1/7, so each day will have 1/7 of the workload which is the default behavior.
    ///
    /// Only days within a card's fuzz range can be chosen, so this shifts reviews by a few days
    /// at most.
    pub days_to_workload_percentage: HashMap<Weekday, f64>,
    /// Specific easy dates. Useful when you are going on vacation, for example, and want minimal workload on those days. These days will have a workload percentage of 0%.
    #[serde(deserialize_with = "toml_date::deserialize_set")]
    pub specific_dates: HashSet<NaiveDate>,
}

impl EasyDaysConfig {
    const ALL_WEEKDAYS: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    /// Normalized share of weekly workload for each weekday (summing to `1.0`).
    /// Unspecified weekdays default to a relative weight of `1.0`.
    pub fn normalized_shares(&self) -> HashMap<Weekday, f64> {
        let total: f64 = Self::ALL_WEEKDAYS
            .iter()
            .map(|day| {
                self.days_to_workload_percentage
                    .get(day)
                    .copied()
                    .unwrap_or(1.0)
            })
            .sum();
        if total <= ALLOWED_F64_ERROR {
            return Self::ALL_WEEKDAYS
                .iter()
                .map(|day| (*day, 1.0 / 7.0))
                .collect();
        }
        Self::ALL_WEEKDAYS
            .iter()
            .map(|day| {
                let raw = self
                    .days_to_workload_percentage
                    .get(day)
                    .copied()
                    .unwrap_or(1.0);
                (*day, raw / total)
            })
            .collect()
    }

    /// Normalized share of weekly workload for `weekday` (all 7 weekdays sum to `1.0`).
    pub fn normalized_share(&self, weekday: Weekday) -> f64 {
        let total: f64 = Self::ALL_WEEKDAYS
            .iter()
            .map(|day| {
                self.days_to_workload_percentage
                    .get(day)
                    .copied()
                    .unwrap_or(1.0)
            })
            .sum();
        if total <= ALLOWED_F64_ERROR {
            return 1.0 / 7.0;
        }
        let raw = self
            .days_to_workload_percentage
            .get(&weekday)
            .copied()
            .unwrap_or(1.0);
        raw / total
    }
}

impl Default for EasyDaysConfig {
    fn default() -> Self {
        let mut days_to_workload_percentage = HashMap::new();
        for weekday in [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ] {
            days_to_workload_percentage.insert(weekday, 1.);
        }
        Self {
            days_to_workload_percentage,
            specific_dates: HashSet::default(),
        }
    }
}

/// The `[queue]` table of the settings: the order review shows the cards it can show today.
///
/// `spares card review` and the web app, on the server or a device's copy, all use this order. Which cards can be shown at all (what is due, and the daily limits) is set
/// elsewhere, such as [`SparesExternalConfig::new_cards_daily_limit`].
///
/// Cards come in these groups, one group after another:
///
/// 1. Learning and relearning cards whose current step is over, the earliest first. They go first
///    so their steps (see [`SparesExternalConfig::learning_steps`]) are not stretched by the cards
///    around them.
/// 2. New cards and review cards, each in their own order ([`Self::new_order`] and
///    [`Self::review_order`]), combined as [`Self::new_review_mix`] says. A review query that
///    sorts, like `spares card review -q 'tag=chess sort_by_desc=c.difficulty'`, orders them by
///    its sort instead (see "Sorting" in [`crate::search`]).
/// 3. Learning and relearning cards whose current step ends within [`Self::learn_ahead_limit`],
///    the earliest first.
/// 4. Cards buried until later today, in the order they were buried.
///
/// Learning and relearning cards whose step ends later than that are not shown until it is
/// within the limit. When they are all that is left, `spares card review` and the web app wait
/// for the next one, showing when it will be.
///
/// For example, to review the cards you are most likely to have forgotten first, and to learn new
/// cards a whole note at a time, in a random order of notes, with subjects taking turns:
///
/// ```toml
/// [queue]
/// review_order = "retrievability"
/// new_order = "random_note"
/// new_review_mix = "interleaved"
/// interleave_by = "top_level_tag"
/// learn_ahead_limit = 1200
/// ```
///
/// The cards of notes with some tags can have orders, limits and steps of their own, through
/// [`Self::presets`]. See [`QueuePreset`].
///
/// # The order notes are learned in
///
/// Notes come in the order they were created, except that a note comes after the notes it builds
/// on, by its links. Notes imported together, or a newer note written for an older one, are
/// created in no particular order: a note on warps may be created a second before the note on the
/// thread hierarchy it builds on, which still comes first. A note's prerequisites move forward to
/// just before the first note that needs them, and every other note keeps its place, since notes
/// added one after another often build on each other without linking. Notes that link to each
/// other in a loop keep the created order between them; `in_link_cycle` searches list them. See
/// [`crate::api::note_position`].
///
/// The order is used by [`Self::new_after_linked_notes`] and
/// [`Self::reviews_after_linked_notes`] (a note waits only for notes before it),
/// [`NewCardOrder::Created`], [`ReviewOrder::Position`], the cards [`ReviewOrder::Due`] finds due
/// at the same time, `"unless_blocking"` sibling burying, goals' projections, and
/// `sort_by_asc=position` searches. Only [`NewCardOrder::NewestFirst`] goes by when notes were
/// created, since what was just written is what it is for. Links are matched on each machine, so
/// the order is too, like the links that hold cards back.
#[serde_with::serde_as]
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct QueueConfig {
    /// The order of review cards (cards that graduated from their learning steps). Defaults to
    /// [`ReviewOrder::Due`].
    pub review_order: ReviewOrder,
    /// The order of new cards. Defaults to [`NewCardOrder::Created`].
    pub new_order: NewCardOrder,
    /// How new cards and review cards are combined. Defaults to [`NewReviewMix::Interleaved`].
    pub new_review_mix: NewReviewMix,
    /// Whether the cards of different subjects take turns, rather than coming in long runs of one
    /// subject. Defaults to [`InterleaveBy::None`].
    ///
    /// Cards of one course are often due together, since they were added the same week, so a
    /// review can be 40 calculus cards and then 40 chemistry ones. Mixing them helps tell similar
    /// concepts apart, and makes each card a little harder to answer, which is what makes
    /// interleaving work. With 6 `math` cards and 3 `chem` cards, and
    /// `interleave_by = "top_level_tag"`:
    ///
    /// ```text
    /// before: m1 m2 m3 m4 m5 m6 c1 c2 c3
    /// after:  m1 c1 m2 m3 c2 m4 m5 c3 m6
    /// ```
    ///
    /// - Each subject is spread over the session in proportion to its size, like the new cards
    ///   of [`NewReviewMix::Interleaved`]: `chem` comes every third card, not every other one. A
    ///   strict turn by turn would show all of `chem` in the first 6 cards, and end with a run of
    ///   `math`.
    /// - Within a subject, cards keep [`Self::review_order`] and [`Self::new_order`], so those
    ///   still decide which cards of a subject come first. A card of a [preset](QueuePreset) keeps
    ///   its preset's order.
    /// - It takes the place of gathering the cards of presets that order differently (see
    ///   [`QueuePreset::review_order`]): subjects take turns across presets, since a run of one
    ///   preset's cards is a run of one subject too. Within a subject, they are still gathered.
    /// - New cards and review cards are each mixed by subject, then combined as
    ///   [`Self::new_review_mix`] says.
    ///
    /// [`InterleaveBy::TopLevelTag`] takes the subjects from the tags. When notes share a
    /// top-level tag, like `math`, use [`InterleaveBy::Preset`] with a preset per subject.
    ///
    /// It applies to group 2 of the list on [`QueueConfig`], new cards and reviews. Learning
    /// cards are left alone, so their steps are not stretched, and so is a review whose query
    /// sorts, since the sort asks for a different order. It is set for the whole queue, not by
    /// preset, since a session mixes the cards of several presets.
    pub interleave_by: InterleaveBy,
    /// How early a learning or relearning card may be shown when nothing else is left, in
    /// seconds. Defaults to 1200 (20 minutes), as in Anki.
    ///
    /// While other cards are left, a learning card waits until its step is over. Once nothing
    /// else is left, a card whose step ends within this limit is shown early, so a session does
    /// not end with waiting out a short step. A card whose step ends later than that is not shown
    /// until it is within the limit, and the review waits for it.
    ///
    /// With the default and steps of 1 and 10 minutes, cards on those steps come back as soon as
    /// nothing else is left, while a card on a 1 hour step waits until 20 minutes of it are left.
    /// Set it to 0 to never show a card before its step is over, or to 86400 (a day) to show any
    /// learning card due today as soon as nothing else is left, as spares did before this
    /// setting.
    ///
    /// Filtered tags are not affected: they show every card in them, whenever it is due.
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub learn_ahead_limit: Duration,
    /// How long a timebox of review lasts, in seconds, like Anki's "Timebox time limit". Unset
    /// by default, for no timeboxes.
    ///
    /// Each time a timebox is over, `spares card review` and the web app's review say how many
    /// cards were rated in it and how long it took, as "25 cards in 15m 3s", after the rating
    /// that ended it. They wait for you to go on, or to end the session, before showing the next
    /// card, and the next timebox starts then. Nothing is stored: timeboxes are only about the
    /// session under way, and a new session starts a new one.
    #[serde_as(as = "Option<serde_with::DurationSeconds<i64>>")]
    pub timebox: Option<Duration>,
    /// Whether the web app's review shows the answer, and then rates or buries the card, on its
    /// own after some seconds, like Anki's auto advance. Unset by default. See [`AutoAdvance`].
    pub auto_advance: Option<AutoAdvance>,
    /// Whether rating a card buries the new cards of its note until the next day. Defaults to
    /// `false`.
    ///
    /// Cards of the same note often give each other away, so seeing one makes the next easier
    /// than it would be on its own. With this set, a new note's cards are learned one a day.
    ///
    /// Siblings are only buried when the card is rated on the day it is reviewed, outside a
    /// filtered tag (the cards of a filtered tag were picked to be studied together), and
    /// undoing the rating unburies them. Buried siblings are listed by `c.scheduler_buried`
    /// queries and unburied with `spares card unbury`.
    ///
    /// `"unless_blocking"` buries them except for a note that later notes with new cards link
    /// to, which [`Self::new_after_linked_notes`] holds back until it is learned. Such a note is
    /// then learned in a day and lets the notes waiting on it through, while every other note
    /// still spreads its cards over days. Here or in a preset, it needs
    /// [`Self::new_after_linked_notes`] on. See [`BuryNewSiblings`].
    pub bury_new_siblings: BuryNewSiblings,
    /// Whether rating a card buries the review cards of its note that are due today until the
    /// next day. Defaults to `false`. See [`Self::bury_new_siblings`].
    ///
    /// [`SparesExternalConfig::disperse_siblings`] keeps siblings from being due on the same day
    /// to begin with; this handles the ones that are anyway, such as after a backlog. Learning
    /// and relearning siblings are never buried, since that would break their steps.
    pub bury_review_siblings: bool,
    /// Tagging the cards you keep burying instead of rating them. On by default: a card buried on
    /// 2 days since it was last rated gets the tag `buried`. See [`TagBuriedConfig`].
    pub tag_buried: TagBuriedConfig,
    /// Whether a new card waits until the notes its note builds on are learned. Defaults to
    /// `false`.
    ///
    /// A note on the chain rule that links to the note defining derivatives, by its keyword,
    /// is hard to learn before the definition was ever seen. With this set, the chain rule's new
    /// cards are not shown while the derivative note has new cards, or cards in learning. Once
    /// they all reach review, the chain rule's cards come up on the next card fetched, in the
    /// same session.
    ///
    /// This matters most when new cards are not shown in the order of their notes, as with
    /// [`NewCardOrder::Random`], [`NewCardOrder::RandomNote`], [`NewCardOrder::NewestFirst`] or
    /// presets. With [`NewCardOrder::Created`], the derivative note already comes first, but the
    /// chain rule's cards can still come before the derivative note's are learned: while those
    /// are in learning, or buried by [`Self::bury_new_siblings`].
    ///
    /// A note builds on the notes its links point to, and on the notes whose
    /// `#lin(rel: "dependent")[…]` links point to it. A `#lin(rel: "related")[…]` link holds
    /// nothing back either way (see [`crate::model::LinkRelation`]).
    ///
    /// So that no card waits for good:
    ///
    /// - Only links to notes earlier in the order notes are learned in hold cards back (see
    ///   [`QueueConfig`]). That is every link but some of those in a loop of notes
    ///   linking to each other, where only links to older notes count, so two notes that link to
    ///   each other cannot hold each other back.
    /// - Only links scoring within [`Self::linked_note_max_score`] count, and links that matched
    ///   no note never do.
    /// - Suspended and user buried cards hold nothing back. Cards buried by the scheduler, or
    ///   until later today, do, since they come back on their own.
    /// - When reviewing a query, only cards matching the query hold cards back.
    ///
    /// Filtered tags are not affected: they show every card in them. Links are only matched when
    /// notes are rendered with linked notes, so a new note holds nothing back until then. They
    /// are not synced and a sync does not match them, so each machine holds cards back by its
    /// own links: the sync server's change only when notes are rendered with linked notes there.
    /// The count of new cards can go up during a session, as the notes they wait for are learned.
    ///
    /// The cards waiting are listed by `c.waiting_on_links` queries. To see what this would hold
    /// back before studying with it, turn it on and run one.
    pub new_after_linked_notes: bool,
    /// Whether a review card waits while a card of a note its note builds on is relearning and
    /// due today. Defaults to `false`. See [`Self::new_after_linked_notes`],
    /// whose rules apply here too.
    ///
    /// When the derivative card lapses, the chain rule's reviews due today wait until it is
    /// relearned, since they likely depend on it. A relearning card due on a later day holds
    /// nothing back, so reviews never wait past the day. Learning and relearning cards never
    /// wait, since that would break their steps.
    ///
    /// Reviews waiting are not counted among the reviews due that leave room for new cards under
    /// [`SparesExternalConfig::reviews_daily_limit`] (see
    /// [`SparesExternalConfig::new_cards_ignore_review_limit`]), since they are not shown today.
    pub reviews_after_linked_notes: bool,
    /// The highest score a link can have and still hold cards back, for
    /// [`Self::new_after_linked_notes`] and [`Self::reviews_after_linked_notes`]. Defaults to
    /// `1.5`.
    ///
    /// Scores are how far the link's text is from the keyword it matched: 0 when they are equal
    /// ignoring case, 0.5 for punctuation, accents or a possessive, 1 for a plural, a stop word
    /// or words run together, 1.5 and 2.5 for one or two typos in a long word, and 2.5 and up for
    /// words that only share a long stem. The default counts every match up to one typo, and
    /// leaves out the matches on a shared stem, which are the most likely to be links to a
    /// related note rather than to the note itself.
    ///
    /// It also picks the links that order notes (see "The order notes are learned in" on
    /// [`QueueConfig`]).
    pub linked_note_max_score: f64,
    /// Settings for the cards of notes with some tags, in place of the top-level ones, by name:
    /// `[queue.presets.<name>]`. Empty by default. See [`QueuePreset`].
    ///
    /// The order they are listed in is their priority: a card whose note matches several presets
    /// uses the first.
    pub presets: IndexMap<String, QueuePreset>,
}

/// A `[queue.auto_advance]` table of the settings: see [`QueueConfig::auto_advance`]. For
/// example, to show the answer after 15 seconds, and rate the card Again if it is still not rated
/// 10 seconds later:
///
/// ```toml
/// [queue.auto_advance]
/// show_answer_after = 15
/// rate_after = 10
/// action = "again"
/// ```
///
/// Only the web app's review advances on its own: `spares card review` waits at its prompt. The
/// timers only run while the page has the focus, and start again from the beginning when it gets
/// it back, so a card nobody looks at is never rated. They also wait while a note, a date picker
/// or the keybindings are open, and `a` turns auto advance off and on for the session. An action
/// goes through the same requests as pressing its button, so undo works as usual, and its time
/// is logged like a rating by hand (see [`SparesExternalConfig::maximum_answer_time`]).
#[serde_with::serde_as]
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AutoAdvance {
    /// How long the front of a card is shown before the answer, in seconds. 0 to wait for the
    /// answer to be shown by hand. Defaults to 0.
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub show_answer_after: Duration,
    /// How long the answer is shown before [`Self::action`], in seconds. 0 to wait for a rating
    /// by hand. Defaults to 0.
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub rate_after: Duration,
    /// What is done to a card whose answer was shown for [`Self::rate_after`]. Defaults to
    /// [`AutoAdvanceAction::Bury`], as in Anki.
    pub action: AutoAdvanceAction,
}

impl Default for AutoAdvance {
    fn default() -> Self {
        Self {
            show_answer_after: Duration::zero(),
            rate_after: Duration::zero(),
            action: AutoAdvanceAction::default(),
        }
    }
}

/// See [`AutoAdvance::action`].
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AutoAdvanceAction {
    /// Rate the card Again.
    Again,
    /// Rate the card Hard.
    Hard,
    /// Rate the card Good.
    Good,
    /// Bury the card until the next day, without rating it.
    #[default]
    Bury,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            review_order: ReviewOrder::default(),
            new_order: NewCardOrder::default(),
            new_review_mix: NewReviewMix::default(),
            interleave_by: InterleaveBy::default(),
            learn_ahead_limit: Duration::minutes(20),
            timebox: None,
            auto_advance: None,
            bury_new_siblings: BuryNewSiblings::No,
            bury_review_siblings: false,
            tag_buried: TagBuriedConfig::default(),
            new_after_linked_notes: false,
            reviews_after_linked_notes: false,
            linked_note_max_score: 1.5,
            presets: IndexMap::new(),
        }
    }
}

/// The `[queue.tag_buried]` table of the settings: tagging the cards you keep burying.
///
/// Burying a card puts it off to the next day. A card you bury on day after day, rather than
/// rating it, is usually one to rewrite, split or drop, like a leech. Once a card has been buried
/// on [`Self::days`] days since it was last rated, it gets [`Self::tag`] as a tag of its own,
/// rather than its note (see [`crate::api::card_tags`]), so `tag=buried` lists them, and its note's
/// file shows it on the card's cloze (`tag:buried`).
///
/// The days need not follow each other, and burying a card again the same day doesn't count. Only
/// burying a card yourself counts (Bury Card and Bury Note in review, and `spares card edit
/// --special-state buried`), not the siblings [`QueueConfig::bury_new_siblings`] buries, nor
/// burying a card until later in the day. Rating the card starts its count again, but leaves the
/// tag, which stays until you take it, e.g. with `spares card edit --tags-to-remove buried`.
/// Undoing the bury undoes the tag too.
///
/// ```toml
/// [queue.tag_buried]
/// days = 3
/// tag = "putting-off"
/// ```
///
/// See [`crate::api::buried_tag`].
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct TagBuriedConfig {
    /// The days a card is buried on, since it was last rated, before it is tagged. Defaults to 2.
    /// `0` turns tagging buried cards off.
    pub days: u32,
    /// The tag given to such cards. Defaults to `"buried"`.
    pub tag: String,
}

impl Default for TagBuriedConfig {
    fn default() -> Self {
        Self {
            days: 2,
            tag: "buried".to_string(),
        }
    }
}

/// A `[queue.presets.<name>]` table of the settings: settings for the cards of notes with some
/// tags, like a deck preset in Anki, where tags play the role of decks. See
/// [`QueueConfig::presets`].
///
/// Subjects often want different settings. Vocabulary does well with many new cards a day in a
/// random order, while a math course wants few new cards, in the order the notes were written,
/// with longer steps. With one set of settings, one of them is always set wrong:
///
/// ```toml
/// [queue]
/// review_order = "due"
///
/// [queue.presets.languages]
/// tags = ["lang"]                  # notes tagged `lang`, or `lang:german`, `lang:french:verbs`...
/// new_cards_daily_limit = 40
/// new_order = "random"
/// review_order = "random"
/// learning_steps = [60, 300, 1800] # 1, 5 and 30 minutes
///
/// [queue.presets.exam]
/// tags = ["biology:cells", "biology:genetics"]
/// new_cards_daily_limit = 5
/// review_order = "retrievability"
/// relearning_steps = [600, 3600]
/// bury_new_siblings = true
/// ```
///
/// A note tagged `lang:german` gets up to 40 new cards a day, in a random order, with steps of 1,
/// 5 and 30 minutes. One tagged `biology:cells` gets 5 new cards a day and its reviews by
/// retrievability. One tagged both uses `languages`, since it is listed first. Notes matching no
/// preset use the top-level settings.
///
/// # Which preset a card uses
///
/// A card uses the first preset, in the order of the settings, one of whose [`Self::tags`] its
/// note has, either exactly or as a parent: `lang` matches the tags `lang` and `lang:german` but
/// not `language` or `old:lang`. Only the note's own tags count, not the filtered tags its cards
/// are in. Changing a note's tags changes its cards' preset right away, for the counts of what was
/// studied today too (see [`Self::new_cards_daily_limit`]).
///
/// A preset can instead, or also, match cards by a search, its [`Self::query`]. One preset per
/// subject, each with a query and a new-card limit, studies several subjects side by side at a
/// pace of their own:
///
/// ```toml
/// [queue.presets.probability]
/// query = 'tag="probability:grad"'
/// new_cards_daily_limit = 5
/// new_order = "random_note"
///
/// [queue.presets.spdes]
/// query = 'tag=spdes or prerequisite_of=(tag=spdes via=(tag=functional-analysis))'
/// new_cards_daily_limit = 8
/// ```
///
/// Since presets are tried in order, a card of both uses `probability`. A query's `tag=` also
/// matches the filtered tags of cards, unlike [`Self::tags`].
///
/// # What a preset can set
///
/// Each setting left out is taken from the top level. A preset can set:
///
/// - Its own daily limits, [`Self::new_cards_daily_limit`] and [`Self::reviews_daily_limit`].
/// - The order of its cards, [`Self::new_order`] and [`Self::review_order`].
/// - Its steps, [`Self::learning_steps`] and [`Self::relearning_steps`].
/// - Sibling burying, [`Self::bury_new_siblings`] and [`Self::bury_review_siblings`].
/// - Whether its cards are only read, not recalled, [`Self::read_only`], and how often they come
///   back.
///
/// Everything else stays global. The FSRS parameters are fitted to the whole review log, so
/// there is one set of them. [`QueueConfig::new_review_mix`], [`QueueConfig::interleave_by`] and
/// [`QueueConfig::learn_ahead_limit`] shape a whole review session, which can mix the cards of
/// several presets. A setting a preset cannot set, or a misspelled one, is an error rather than
/// silently ignored.
#[serde_with::serde_as]
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct QueuePreset {
    /// The tags whose notes use this preset, along with their child tags. This or
    /// [`Self::query`] must be set.
    pub tags: Vec<String>,
    /// A search whose cards use this preset, as in `query = "tag=spdes or
    /// prerequisite_of=(tag=spdes depth<=2)"`, for a set of cards tags don't describe, like an
    /// exam's notes and what they build on. With [`Self::tags`] too, a card uses the preset if
    /// either matches it. Unset by default.
    ///
    /// It is a search of cards, as `spares card search` runs, so a card field like
    /// `c.state=new` makes some cards of a note use the preset and not others. It can't sort,
    /// limit, or use `c.cloze`.
    ///
    /// A query is slower than tags, since it runs on every queue query: prefer tags when they
    /// say the same thing.
    pub query: Option<String>,
    /// [`Self::query`] compiled to the SQL of its card ids, by
    /// [`SparesExternalConfig::validate`].
    #[serde(skip)]
    pub(crate) query_sql: Option<String>,
    /// The ids of [`Self::query`]'s cards, comma-separated, once
    /// [`resolve_preset_queries`](crate::api::preset::resolve_preset_queries) has looked them up.
    #[serde(skip)]
    pub(crate) query_ids: ResolvedIds,
    /// The most new cards of this preset to study each day. Like
    /// [`SparesExternalConfig::new_cards_daily_limit`], which still caps the total.
    ///
    /// For example, with a top-level limit of 50 and 40 here, a day can have 40 new cards of this
    /// preset and 10 others, or 50 others, but not 40 and 20. The cards studied today count
    /// toward the preset their note matches now, so retagging a note moves its reviews of today
    /// to its new preset.
    pub new_cards_daily_limit: Option<u32>,
    /// The most review cards of this preset to study each day. Like
    /// [`SparesExternalConfig::reviews_daily_limit`], which still caps the total, and with
    /// [`SparesExternalConfig::new_cards_ignore_review_limit`] applying to it the same way: unless
    /// that is set, this preset's new cards count toward it too, and only fill the room this
    /// preset's reviews due today leave under it.
    pub reviews_daily_limit: Option<u32>,
    /// The order of this preset's review cards, in place of [`QueueConfig::review_order`].
    ///
    /// In a review mixing presets that order cards differently, cards are gathered by order: the
    /// cards of the first preset listed come first (with those of any later preset that orders
    /// them the same way, top level included), then those of the next preset with another order,
    /// and so on. To study one preset in its own order, review its tag, as in `spares card review
    /// -q 'tag=lang'`.
    pub review_order: Option<ReviewOrder>,
    /// The order of this preset's new cards, in place of [`QueueConfig::new_order`]. Cards of
    /// presets with different orders are gathered as for [`Self::review_order`].
    pub new_order: Option<NewCardOrder>,
    /// This preset's learning steps, in seconds, in place of
    /// [`SparesExternalConfig::learning_steps`]. The same rules apply.
    ///
    /// They are used when a card is rated, and when its history is replayed, as by `spares card
    /// reschedule` or by a sync. A card that changes preset in the middle of its steps continues
    /// on the new preset's steps.
    #[serde_as(as = "Option<Vec<serde_with::DurationSeconds<i64>>>")]
    pub learning_steps: Option<Vec<Duration>>,
    /// This preset's relearning steps, in seconds, in place of
    /// [`SparesExternalConfig::relearning_steps`]. See [`Self::learning_steps`]. `spares card
    /// optimize` still assumes the top-level number of relearning steps.
    #[serde_as(as = "Option<Vec<serde_with::DurationSeconds<i64>>>")]
    pub relearning_steps: Option<Vec<Duration>>,
    /// Whether rating a card of this preset buries the new cards of its note, in place of
    /// [`QueueConfig::bury_new_siblings`]: `true`, `false` or `"unless_blocking"`. Siblings are
    /// cards of the same note, so they always share the preset.
    pub bury_new_siblings: Option<BuryNewSiblings>,
    /// Whether rating a card of this preset buries its note's review cards due today, in place
    /// of [`QueueConfig::bury_review_siblings`].
    pub bury_review_siblings: Option<bool>,
    /// Whether this preset's cards are only read, not recalled: cards worth seeing now and then,
    /// like a long proof that is not on the exam, without trying to remember them. `false` by
    /// default.
    ///
    /// Review shows a read-only card's front as usual, and its back when asked, but has one
    /// rating for it, Seen, instead of FSRS's four. Each time it is seen, it comes back after a
    /// longer interval, whatever was remembered: [`Self::read_first_interval`] after it is first
    /// seen, then each interval [`Self::read_interval_factor`] times the one before, up to
    /// [`Self::read_maximum_interval`]. With the defaults, 1, 2.5, 6.25, 15.6 and then 30 days.
    ///
    /// - Seen is a rating of the `read` scheduler, so the review log keeps it apart from the
    ///   FSRS reviews: it is not a lapse, nor a review of true retention or the answer buttons,
    ///   and the optimizer leaves out the cards that have one. The card's state is `read`
    ///   (`c.state=read`), which the queue, its daily limits and sibling burying treat as a
    ///   review. A goal's [`retention`](Goal::retention) doesn't bring it back early, and
    ///   `spares goal` counts it apart, as read-only, out of the new cards left to learn.
    /// - Its new cards count toward this preset's [`Self::new_cards_daily_limit`] and the
    ///   top-level one, as any preset's do, so a preset listed before the presets of a course
    ///   takes its read-only cards out of their limits. Without a limit of its own, the top-level
    ///   one is all that holds them back.
    /// - A card that was rated with FSRS before restarts at the first interval when it is first
    ///   seen. A card that leaves the preset keeps its due date, and is rated with FSRS again at
    ///   its next review, from its FSRS reviews before it became read-only, or as a new card if
    ///   it had none.
    ///
    /// ```toml
    /// [queue.presets.exam-skim]       # listed first, so it wins over the exam's presets
    /// query = 'tag="exam:skim"'       # card tags too, so one cloze of a note can be read-only
    /// read_only = true
    /// new_cards_daily_limit = 5
    /// ```
    pub read_only: bool,
    /// How long after a read-only card is first seen it comes back, in seconds. One day by
    /// default. Only with [`Self::read_only`].
    #[serde_as(as = "Option<serde_with::DurationSeconds<i64>>")]
    pub read_first_interval: Option<Duration>,
    /// How many times longer each interval of a read-only card is than the one before. 2.5 by
    /// default, and at least 1. Only with [`Self::read_only`].
    pub read_interval_factor: Option<f64>,
    /// The longest interval of a read-only card, in seconds. 30 days by default. Only with
    /// [`Self::read_only`].
    #[serde_as(as = "Option<serde_with::DurationSeconds<i64>>")]
    pub read_maximum_interval: Option<Duration>,
}

/// When a [read-only](QueuePreset::read_only) card comes back after it is seen: the settings of
/// its preset, with their defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReadSchedule {
    pub first_interval: Duration,
    pub factor: f64,
    pub maximum_interval: Duration,
}

impl Default for ReadSchedule {
    fn default() -> Self {
        Self {
            first_interval: Duration::days(1),
            factor: 2.5,
            maximum_interval: Duration::days(30),
        }
    }
}

impl ReadSchedule {
    /// The interval after a card is seen, when it was seen `seen_before` times before (since it
    /// last became read-only).
    ///
    /// For example, with the defaults, 1 day after the first time (`seen_before = 0`), 2.5 days
    /// after the second, and 30 days from the fifth on.
    pub fn interval(&self, seen_before: usize) -> Duration {
        #[expect(clippy::cast_precision_loss, reason = "seconds of an interval")]
        let (first, maximum) = (
            self.first_interval.num_seconds() as f64,
            self.maximum_interval.num_seconds() as f64,
        );
        let exponent = i32::try_from(seen_before).unwrap_or(i32::MAX);
        let seconds = (first * self.factor.powi(exponent)).min(maximum);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "at most the maximum interval"
        )]
        Duration::seconds(seconds.round() as i64)
    }
}

impl QueuePreset {
    /// [`Self::read_only`]'s schedule, or `None` if the preset's cards are recalled.
    pub(crate) fn read_schedule(&self) -> Option<ReadSchedule> {
        let default = ReadSchedule::default();
        self.read_only.then(|| ReadSchedule {
            first_interval: self.read_first_interval.unwrap_or(default.first_interval),
            factor: self.read_interval_factor.unwrap_or(default.factor),
            maximum_interval: self
                .read_maximum_interval
                .unwrap_or(default.maximum_interval),
        })
    }
}

/// The card ids a [`QueuePreset::query`] found, looked up once per config read, so the queries of
/// a request share them. Clones of a config share them too. Always equal, since they are derived
/// from the query.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResolvedIds(pub(crate) std::sync::Arc<OnceLock<String>>);

impl PartialEq for ResolvedIds {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl QueuePreset {
    /// Whether this preset sets anything that changes how its cards are scheduled or buried, as
    /// [`SparesExternalConfig::for_preset`] applies.
    fn changes_rating(&self) -> bool {
        self.learning_steps.is_some()
            || self.relearning_steps.is_some()
            || self.bury_new_siblings.is_some()
            || self.bury_review_siblings.is_some()
            || self.read_only
    }

    /// Whether this preset has a daily limit of its own.
    pub(crate) fn has_limits(&self) -> bool {
        self.new_cards_daily_limit.is_some() || self.reviews_daily_limit.is_some()
    }
}

/// The order of review cards. See [`QueueConfig::review_order`].
///
/// Cards that tie are shown in the order of their ids, so the order is the same every time it is
/// computed.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOrder {
    /// `"due"`: the card that has been due the longest first, then cards of earlier notes, in the
    /// order notes are learned in (see [`QueueConfig`]), since later notes may build on them.
    #[default]
    Due,
    /// `"retrievability"`: the card you are least likely to remember first, as the scheduler that
    /// last reviewed it predicts (FSRS from its stability and the time since its last review).
    /// Only cards of the same scheduler are ordered by retrievability against each other. When you
    /// are behind, this saves the cards that are slipping before the ones that would keep, at the
    /// cost of cards with short intervals waiting longer than their due date.
    Retrievability,
    /// `"relative_overdueness"`: the card that is the most overdue compared to its interval
    /// first. A card 3 days late on a 3 day interval (100% overdue) comes before one 10 days late
    /// on a 100 day interval (10% overdue). Similar to [`Self::Retrievability`], from the due date
    /// rather than the memory model.
    RelativeOverdueness,
    /// `"difficulty_descending"`: the hardest card first, by its FSRS difficulty.
    DifficultyDescending,
    /// `"difficulty_ascending"`: the easiest card first, by its FSRS difficulty.
    DifficultyAscending,
    /// `"random"`: a random order. It is the same all day, so a session picked up again later in
    /// the day continues where it left off, and changes the next day.
    Random,
    /// `"position"`: cards of earlier notes first, in the order notes are learned in (see
    /// [`QueueConfig`]), regardless of when they are due: by when notes were created, with a
    /// note's prerequisites before it. Useful when notes build on earlier ones, like the notes of
    /// a course. `"note_created"`, its old name, is read as this too.
    #[serde(alias = "note_created")]
    Position,
}

/// The order of new cards. See [`QueueConfig::new_order`].
///
/// Cards that tie are shown in the order of their ids.
#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NewCardOrder {
    /// `"created"`: cards of the oldest notes first, and a note's cards in the order they appear
    /// in it. Since newer notes may build on older ones, this learns them in that order, and a
    /// note's prerequisites come before it even when newer (see "The order notes are learned in"
    /// on [`QueueConfig`]).
    #[default]
    Created,
    /// `"newest_first"`: cards of the newest notes first, and a note's cards in the order they
    /// appear in it. Useful to learn what you just wrote down while it is still fresh.
    NewestFirst,
    /// `"random"`: a random order of cards. It is the same all day and changes the next day.
    Random,
    /// `"random_note"`: a random order of notes, with each note's cards together, in the order
    /// they appear in it. It is the same all day and changes the next day.
    RandomNote,
}

/// Whether rating a new card buries the other new cards of its note. See
/// [`QueueConfig::bury_new_siblings`]. Written `true`, `false` or `"unless_blocking"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuryNewSiblings {
    /// `false`
    #[default]
    No,
    /// `true`
    Yes,
    /// `"unless_blocking"`: except for a note that newer notes with new cards build on
    UnlessBlocking,
}

impl From<bool> for BuryNewSiblings {
    fn from(bury: bool) -> Self {
        if bury { Self::Yes } else { Self::No }
    }
}

impl Serialize for BuryNewSiblings {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::No => serializer.serialize_bool(false),
            Self::Yes => serializer.serialize_bool(true),
            Self::UnlessBlocking => serializer.serialize_str("unless_blocking"),
        }
    }
}

impl<'de> Deserialize<'de> for BuryNewSiblings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Bool(bool),
            Text(String),
        }
        match Written::deserialize(deserializer)? {
            Written::Bool(bury) => Ok(bury.into()),
            Written::Text(text) if text == "unless_blocking" => Ok(Self::UnlessBlocking),
            Written::Text(text) => Err(serde::de::Error::custom(format!(
                "`{text}` is not true, false or \"unless_blocking\""
            ))),
        }
    }
}

/// How new cards and review cards are combined. See [`QueueConfig::new_review_mix`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NewReviewMix {
    /// `"interleaved"`: new cards are spread evenly among review cards. With 100 reviews and 20
    /// new cards left, every sixth card is new. Only new cards that today's limit still allows are
    /// counted, so they are spread over the whole session rather than shown at its start.
    #[default]
    Interleaved,
    /// `"new_first"`: all new cards, then all review cards.
    NewFirst,
    /// `"reviews_first"`: all review cards, then all new cards.
    ReviewsFirst,
}

/// How the cards of different subjects are mixed. See [`QueueConfig::interleave_by`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InterleaveBy {
    /// `"none"`: cards are not mixed by subject, and come in their order alone.
    #[default]
    None,
    /// `"top_level_tag"`: cards are mixed by the top-level tag of their note, so `math:analysis`
    /// and `math:algebra` count as `math`.
    ///
    /// A note with several top-level tags counts as the first in alphabetical order. Notes keep
    /// no order of their tags, and that one is the same every time. The tags of
    /// [`SparesExternalConfig::marked_tag_name`] and [`LeechConfig::tag_name`] are left out, since
    /// they say how a note is doing rather than what it is about. Notes with no other tag are
    /// mixed in as a subject of their own.
    TopLevelTag,
    /// `"preset"`: cards are mixed by their [preset](QueueConfig::presets), and the cards of no
    /// preset are a subject of their own.
    ///
    /// The subjects are what you choose, rather than what tags happen to be first: with one
    /// preset per course, each matching its course's tag or [query](QueuePreset::query), the
    /// courses take turns even when every note is also tagged `math`, which
    /// [`Self::TopLevelTag`] would see as one subject.
    Preset,
}

/// The `[leech]` table of the settings: cards you keep forgetting.
///
/// A card lapses when it fails a review after it graduated from its learning steps: it is given a
/// rating its scheduler does not count as a pass, like FSRS's Again (failing during learning or
/// relearning steps does not count). A card that has lapsed
/// [`Self::lapses_threshold`] times is a leech: reviewing it again and again costs more time than
/// it is worth, and the note is usually better rewritten, split up, or dropped. `spares card
/// leeches` lists them.
///
/// ```toml
/// [leech]
/// lapses_threshold = 8
/// action = "suspend"
/// tag_name = "leech"
/// ```
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LeechConfig {
    /// The number of lapses at which a card becomes a leech. Defaults to 8.
    pub lapses_threshold: u32,
    /// What to do with a card once it becomes a leech. Defaults to [`LeechAction::Tag`].
    ///
    /// It is done on the lapse that reaches [`Self::lapses_threshold`], and again every half of
    /// it after (every 4 lapses with the default of 8), in case the card was let back in without
    /// being fixed. Undoing the rating undoes it too.
    pub action: LeechAction,
    /// The tag [`LeechAction::Tag`] and [`LeechAction::Suspend`] add to a leech's note, so you can
    /// find the notes to fix with `tag=leech`. Tags belong to notes, so the note's other cards
    /// get it too. Defaults to `"leech"`.
    pub tag_name: String,
}

/// What to do with a card once it becomes a leech. See [`LeechConfig::action`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeechAction {
    /// `"tag"`: add [`LeechConfig::tag_name`] to the card's note, and keep reviewing it.
    #[default]
    Tag,
    /// `"suspend"`: add [`LeechConfig::tag_name`] to the card's note, and suspend the card, so it
    /// is not reviewed again until you unsuspend it, presumably after fixing it.
    Suspend,
    /// `"none"`: nothing. Leeches are still listed by `spares card leeches`.
    None,
}

impl Default for LeechConfig {
    fn default() -> Self {
        Self {
            lapses_threshold: 8,
            action: LeechAction::default(),
            tag_name: "leech".to_string(),
        }
    }
}

impl LeechConfig {
    /// Whether a card that now has `lapses` lapses, the last of them just now, should get
    /// [`Self::action`].
    pub(crate) fn acts_on(&self, lapses: u32) -> bool {
        let interval = (self.lapses_threshold / 2).max(1);
        self.action != LeechAction::None
            && lapses >= self.lapses_threshold
            && (lapses - self.lapses_threshold).is_multiple_of(interval)
    }
}

/// The `[statistics]` table of the settings. It changes only how statistics are shown, not how
/// cards are scheduled, so changing it needs no `spares card reschedule`: every past review is
/// counted again under it the next time statistics load.
///
/// ```toml
/// [statistics]
/// mature_threshold_days = 21
/// ```
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct StatisticsConfig {
    /// The interval, in whole days, from which a card is mature rather than young. Defaults to
    /// 21, as in Anki.
    ///
    /// A review is mature when the card's interval going into it, the interval its previous
    /// review gave it, was at least this long; a card is mature when the time from its last
    /// review to its due date is. With `mature_threshold_days = 7`, a card reviewed on Monday and
    /// given an interval of 7 days is mature, and so is its review the next Monday. Statistics
    /// split Reviews, True retention, Answer buttons and Card counts by it, and label their
    /// columns with it, e.g. "Mature (≥ 7 days)".
    pub mature_threshold_days: u32,
}

impl Default for StatisticsConfig {
    fn default() -> Self {
        Self {
            mature_threshold_days: 21,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ParserConfig {
    pub markdown: MarkdownParserConfig,
}

#[serde_with::serde_as]
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is an independent setting"
)]
pub struct SparesExternalConfig {
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub maximum_interval: Duration,
    /// Cards due in less than this duration will not be rescheduled to respect their desired retention.
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub minimum_interval: Duration,
    /// The most new cards to study each day. A card counts once it is first rated, whether or not
    /// it graduates that day. Defaults to 20.
    ///
    /// Unless [`Self::new_cards_ignore_review_limit`] is set, new cards are also held back by
    /// [`Self::reviews_daily_limit`].
    ///
    /// A [preset](QueuePreset::new_cards_daily_limit) can have a limit of its own for its cards,
    /// within this one.
    pub new_cards_daily_limit: u32,
    /// The most review cards to study each day. A card counts once it is rated while in review,
    /// that is, after it graduated from its learning steps. Cards in learning or relearning steps
    /// are never held back, so a card forgotten today can still be relearned once the limit is
    /// reached. Defaults to the largest allowed, 4294967295, so reviews are never held back.
    ///
    /// When the limit is reached, review cards still due wait until the next day, when they are
    /// shown in [`QueueConfig::review_order`]. Ordering by
    /// [`ReviewOrder::Retrievability`] then makes sure the cards held back are the ones most
    /// likely to still be remembered.
    ///
    /// Like the new card limit, this applies to `spares card review` with or without `--query`,
    /// and not to filtered tags, which show every card in them. A query with `limit` (a review
    /// snapshot) leaves out review cards once the limit is reached, but is otherwise limited by
    /// its own `limit`s.
    ///
    /// A [preset](QueuePreset::reviews_daily_limit) can have a limit of its own for its cards,
    /// within this one.
    pub reviews_daily_limit: u32,
    /// Whether new cards may be studied regardless of [`Self::reviews_daily_limit`]. Defaults to
    /// `false`, as in Anki: new cards then count toward the review limit too, and are only shown
    /// while the reviews due today still leave room under it. With a limit of 200 and 190 reviews
    /// due, at most 10 new cards are shown, however high [`Self::new_cards_daily_limit`] is, so
    /// a backlog of reviews stops new cards from adding to it.
    pub new_cards_ignore_review_limit: bool,
    /// The hour, 0 to 23, at which a new day of study starts, in local time. Defaults to 4, as
    /// Anki's "Next day starts at" does, so that reviews late at night still count for the day
    /// they belong to: with the default, a review at 1 AM counts for the day before.
    ///
    /// Everything that goes by days uses it: the daily limits, what is due today, burying siblings
    /// until the next day, the random orders that change each day, the days of
    /// [load balancing](Self::load_balance) and [easy days](Self::easy_days), the days between
    /// reviews that the FSRS optimizer learns from, statistics and the review heatmap, and `today`
    /// and dates in searches (`created_at=2026-10-17` is from 4 AM that day to 4 AM the day
    /// after). Hours in statistics stay the hours of the clock.
    ///
    /// A card is due at the time of day it was last reviewed, a whole number of days later, so its
    /// due day moves with this setting just like the day of its review. Changing it during the
    /// day can unbury the cards buried today early, or leave them buried until the next day.
    ///
    /// The hour is read in [`Self::time_zone`].
    pub day_starts_at: u8,
    /// The time zone days of study are told apart in, as an IANA name such as
    /// `America/New_York`. Unset by default, to use the zone of the machine the server runs on.
    ///
    /// It goes with [`Self::day_starts_at`]: a day starts at that hour in this zone. Everything
    /// [`Self::day_starts_at`] lists follows it, including `today` and dates in searches and the
    /// days of statistics, which then ignore the zone a client asks for.
    ///
    /// Without it, the laptop and a sync server only agree on days if their machines are set to
    /// the same zone (`spares deploy` sets the server's to the laptop's), and a server of several
    /// users counts days in one zone for all of them. The collection's settings sync, so setting
    /// it on one device is enough, and each user of a server has their own. Anki follows the zone of the device studied on, so travelling
    /// changes its days; this stays put until it is changed, which is the thing to do after a
    /// move for good.
    ///
    /// As with [`Self::day_starts_at`], changing it during the day can unbury the cards buried
    /// today early, or leave them buried until the next day.
    pub time_zone: Option<String>,
    /// The longest an answer counts for, in seconds. Unset by default, which caps nothing: answers
    /// are logged, counted in statistics and shown in a card's review log as long as they took,
    /// and only study pace and the time estimates of review count a review for at most 15
    /// minutes. Anki's "Maximum answer seconds" is the same setting, with a default of 60.
    ///
    /// A card left on screen while you are away would otherwise count for all that time, and
    /// inflate the time spent in statistics and the time estimates of review. When set, the time
    /// to recall a card counts for at most this, and the time to rate it for what is left of it,
    /// so the two together never count for more. Negative times count as 0.
    ///
    /// Answers are then logged capped, which loses the time they really took for good. The time
    /// of reviews logged before this setting, or under a higher one, is capped when it is read, so
    /// changing it changes the time of every review counted, old ones included. The review log of
    /// a card shows the capped times too. Unsetting it shows the old reviews' stored times again,
    /// but not the time capped off answers logged while it was set.
    #[serde_as(as = "Option<serde_with::DurationSeconds<i64>>")]
    pub maximum_answer_time: Option<Duration>,
    /// The tag that review's "Tag note" action (`t`) puts on a note to come back to later, like
    /// Anki's marked notes. It is a note tag, unlike a card's colored flag (`c.flag`). Defaults to
    /// `"marked"`.
    pub marked_tag_name: String,
    /// The tag of notes that are never shared: `spares note export --share` leaves out the notes
    /// with it or a tag under it, such as `private:health`. Defaults to `"private"`.
    pub private_tag_name: String,
    /// Delays between the same-day reviews of a new card before it graduates to review, in
    /// seconds. Each must be shorter than a day, in increasing order. Empty to graduate on the
    /// first answer. A [preset](QueuePreset::learning_steps) can have its own.
    #[serde_as(as = "Vec<serde_with::DurationSeconds<i64>>")]
    pub learning_steps: Vec<Duration>,
    /// Like [`Self::learning_steps`], for a card in review that was forgotten. Empty to keep it
    /// in review with a short interval instead. A [preset](QueuePreset::relearning_steps) can
    /// have its own.
    #[serde_as(as = "Vec<serde_with::DurationSeconds<i64>>")]
    pub relearning_steps: Vec<Duration>,
    /// The shortest delay FSRS-7 gives a card within a day, outside its steps, in seconds.
    /// Defaults to 60, a minute.
    ///
    /// FSRS-7 models memory within a day, so the interval it gives can be under a day, as after a
    /// lapse with no [relearning steps](Self::relearning_steps), or while a card's memory is
    /// still weak. An interval under 12 hours is then given as it is, to the second, rather than
    /// rounded up to a day, and the card waits in learning, or relearning if it had been in
    /// review, like a card on a step. This is the least it waits. Set it to 43200 (12 hours) or
    /// more to keep every interval FSRS gives to whole days, as under FSRS-6, which this does not
    /// apply to.
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub fsrs_minimum_interval: Duration,
    /// The most reviews a card may have in a day of study before FSRS-7 gives it a later day.
    /// Defaults to 5.
    ///
    /// Every review of the day counts, steps included, but steps are never cut short: this only
    /// stops FSRS-7 itself bringing the card back the same day (see
    /// [`Self::fsrs_minimum_interval`]). 0 or 1 never does.
    pub fsrs_maximum_same_day_reviews: u32,
    /// The FSRS model's parameters: 34 for FSRS-7, which cards are scheduled with by default. 21
    /// for FSRS-6, or 19 or 17 from FSRS-5 or FSRS-4.5, schedule with that version instead, so
    /// parameters from Anki work too. Empty to use the FSRS-7 defaults, which are fitted to many
    /// people's reviews. `spares card optimize --apply` sets these from your review history, always
    /// as FSRS-7's. Run `spares card reschedule` after changing them by hand, or after moving from
    /// FSRS-6 to FSRS-7, so that every card's memory is worked out again by the new model.
    pub fsrs_parameters: Vec<f32>,
    /// The day of study `fsrs_parameters` were last fitted to the review history, which
    /// `spares card optimize --apply` (or applying them in the web app) writes. Unset for
    /// parameters set by hand or copied from Anki, which count as never optimized. With
    /// [`Self::fsrs_parameters_review_count`], it tells when optimizing again is worth it (see
    /// [`crate::api::scheduler::optimize_status`]). It syncs with the parameters, so every device
    /// agrees on it.
    #[serde(default, deserialize_with = "toml_date::deserialize_option")]
    pub fsrs_parameters_fitted_at: Option<NaiveDate>,
    /// How many reviews `fsrs_parameters` were fitted to, written with
    /// [`Self::fsrs_parameters_fitted_at`]. The reviews since are today's count less this.
    pub fsrs_parameters_review_count: Option<usize>,
    /// Fit the parameters again by itself once 500 reviews or 30 days have passed since they were
    /// last fitted, and offer them in the web app if they predict the review history clearly
    /// better (see [`crate::api::scheduler::AUTO_OPTIMIZE_MIN_IMPROVEMENT`]). Nothing is saved or
    /// rescheduled until you apply them there. Off by default.
    ///
    /// Only the root of the sync chain optimizes by itself, the host with no `[sync] url`, so that
    /// two hosts never optimize at once, and the parameters reach the others through this file as
    /// usual. Elsewhere it is ignored, and the web app only suggests optimizing.
    pub auto_optimize: bool,
    /// The first day of study whose reviews `spares card optimize` learns from, as `"2026-01-31"`,
    /// like Anki's "Ignore reviews before". Unset by default, to learn from every review.
    ///
    /// Use it to leave out reviews from before a change of habits, or of a deck imported from
    /// elsewhere. Days are days of study (see [`Self::day_starts_at`] and [`Self::time_zone`]).
    /// The optimizer only learns from a card's history from its first review as a new card, so a
    /// card first studied before this day is left out, not only its early reviews.
    ///
    /// It only changes the parameters fitted. The memory state of each card, when rescheduling or
    /// in its review log, is still worked out from all of its reviews.
    #[serde(default, deserialize_with = "toml_date::deserialize_option")]
    pub fsrs_optimizer_ignore_reviews_before: Option<NaiveDate>,
    /// Spread reviews so that each day has a similar number of cards due, in proportion to its
    /// easy-day workload percentage.
    pub load_balance: bool,
    /// Avoid scheduling cards of the same note on the same or nearby days, so that reviewing one
    /// does not give away the answer to another.
    pub disperse_siblings: bool,
    /// Let `spares card reschedule` (and `spares card optimize --apply`, or a change to a card's
    /// desired retention) move cards whose due date was moved since their last review: set by
    /// hand, postponed, advanced or moved past a break by `spares card break`. Off by default, so
    /// those cards keep the due date they were given until they are next reviewed. Their memory
    /// state is still recomputed, and the other cards are placed around them.
    ///
    /// For example, after setting a card due on the day of an exam, rescheduling for new FSRS
    /// parameters leaves it there. With `reschedule_moved_cards = true`, it is given the due date
    /// its review history calls for, like every other card.
    pub reschedule_moved_cards: bool,
    pub easy_days: EasyDaysConfig,
    /// The order review shows cards in. See [`QueueConfig`].
    pub queue: QueueConfig,
    pub leech: LeechConfig,
    pub statistics: StatisticsConfig,
    pub parser: ParserConfig,
    pub image_occlusion: ImageOcclusionConfig,
    pub overlapper: OverlapperConfig,
    #[serde_as(as = "serde_with::DurationSeconds<i64>")]
    pub set_card_due_date_duration: Duration,
    pub sync: SyncConfig,
    /// Compile the notes and cards of parsers that render in the browser, and write their cards'
    /// raw files. Web clients compile these cards themselves from the database, so a remote server
    /// can turn this off to save compute. Keep it on where notes are rendered before
    /// `spares sync cloud`, since rendering is what records the files their sources read.
    pub render_browser_parsers: bool,
    /// The command `spares card review` plays audio clips with, followed by each clip's path.
    /// Defaults to `afplay` on macOS and `mpv --no-video` elsewhere.
    pub audio_player: String,
    /// The command `spares card review` reads text aloud with (see [`crate::parsers::tts`]), split
    /// into arguments at whitespace. In each argument, `{text}` is replaced by the text,
    /// `{lang}` by its language (as `fr-FR`), `{voice}` by its voice and `{speed}` by its speed.
    /// An argument with a placeholder that has no value, such as `--voice={voice}` for text without
    /// a voice, is left out. Without `{text}`, the text is the last argument. Unset by default, so
    /// text is not read. For example, `say --voice={voice} {text}` on macOS, or
    /// `espeak-ng -v {lang} {text}`.
    pub tts_command: Option<String>,
    /// Exams, or other dates by which a set of cards should be known, by name:
    /// `[goals.<name>]`. Empty by default. See [`Goal`].
    pub goals: IndexMap<String, Goal>,
    /// The web app's preferences, which every browser shares: the note editors' options under
    /// `[web.editor]` (`vim_keybindings`, `line_numbers`, `spellcheck`, `close_brackets`, `font`,
    /// `font_size`), `show_review_timer`, `read_aloud`, the tables' columns (`notes_columns`,
    /// `cards_columns`) and how the graph is drawn (`graph`). The web app writes them as they are
    /// changed there (`PATCH /api/settings/web`, not logged for undo); a key left out takes the
    /// browser's default.
    ///
    /// Unlike every other table here, its keys aren't checked: they are the web app's, which
    /// checks each value as it reads it and uses its default for one it doesn't know. Only
    /// preferences go here, things chosen to be the same everywhere, not state the app records as
    /// it is used (which panel is open, the last search): that stays in the browser.
    ///
    /// ```toml
    /// [web]
    /// show_review_timer = false
    ///
    /// [web.editor]
    /// vim_keybindings = { fine = true, coarse = false } # with a mouse, and on touchscreens
    /// font_size = 14
    /// ```
    pub web: serde_json::Map<String, serde_json::Value>,
    /// The [read-only](QueuePreset::read_only) schedule of the card these settings rate, set by
    /// [`Self::for_preset`] for a card of a read-only preset, which the `read` scheduler rates.
    /// `None` at the top level.
    #[serde(skip)]
    pub(crate) read_schedule: Option<ReadSchedule>,
}

/// A `[goals.<name>]` table of the settings: a set of cards to know by a date, like an exam's.
///
/// ```toml
/// [goals.may-exam]
/// date = "2027-05-01"
/// learned_by = "2027-04-01"
/// retention = 0.95
/// query = 'tag="probability:grad" or tag=spdes or prerequisite_of=(tag=spdes via=(tag=functional-analysis))'
/// milestones = [{ date = 2027-01-07, new_left = 452, note = "Re-optimize FSRS" }]
/// notes = """
/// Study the exam first each day, and finish the day's learning cards.
/// """
///
/// [goals.may-exam.parts]
/// probability = 'tag="probability:grad"'
/// spdes = "tag=spdes"
/// ```
///
/// A goal does three things:
///
/// - `spares goal` (and the web app's statistics) report on it: for the goal and each of
///   its [`Self::parts`], how many cards are new, learning and learned, how many new cards a day
///   learn the rest by [`Self::learned_by`], when the pace of the last two weeks would, the cards
///   learned and reviewed week by week, how many cards would be below the
///   [`Self::retention`] on the day if not reviewed again, and how each of its
///   [`Self::milestones`] is going.
/// - Searches find its cards by name, as in `goal=may-exam` or `goal="may-exam/prob 1"` for a part.
/// - With a [`Self::retention`], rating one of its cards before [`Self::date`] keeps the card
///   from being due after it with less than that recall on the day. See [`Self::retention`].
///
/// Once the date has come, the goal changes nothing, and can be deleted.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    /// The day of the exam, as `2027-05-01` (quoted or not). The goal ends when that day starts
    /// (at [`SparesExternalConfig::day_starts_at`]).
    #[serde(deserialize_with = "toml_date::deserialize")]
    pub date: NaiveDate,
    /// A search of the goal's cards, as `spares card search` runs. It can't sort, limit, or use
    /// `c.cloze`.
    pub query: String,
    /// The day by which every new card should be learned, like [`Self::date`], so the weeks
    /// after it are for reviewing. Defaults to [`Self::date`]. The pace `spares goal` asks
    /// for is worked out to it.
    #[serde(default, deserialize_with = "toml_date::deserialize_option")]
    pub learned_by: Option<NaiveDate>,
    /// The recall to have on [`Self::date`], from 0 to 1, as in `0.95`. Unset by default, so the
    /// goal changes no due date.
    ///
    /// When a card of the goal is rated before the date, and its next due date is after the date,
    /// spares checks how likely it would be recalled on the day without another review. If it is
    /// less than this, the card is instead due when its recall falls to this, which is before the
    /// date, so it is reviewed once more. Cards that would still be recalled well enough are left
    /// alone, so this adds only the reviews the date needs.
    ///
    /// It applies when a card is rated, like load balancing: rescheduling from the review log
    /// (`spares card reschedule`, a sync's replay) gives the scheduler's own due dates.
    #[serde(default)]
    pub retention: Option<f64>,
    /// Parts of the goal reported on separately, by name, each a search, as in
    /// `spdes = "tag=spdes"`. A part's cards are the goal's cards that its search also finds.
    /// Empty by default.
    #[serde(default)]
    pub parts: IndexMap<String, String>,
    /// Targets on the way to [`Self::learned_by`]: by the start of each milestone's day, at most
    /// so many of the goal's cards should still be new, as in
    /// `milestones = [{ date = 2027-01-07, new_left = 452 }]` (above any `[goals.<name>.parts]`
    /// table). Empty by default.
    ///
    /// `spares goal` works out the pace each milestone needs, from today and the cards new
    /// now, and whether the pace of the last two weeks reaches it, for the goal and for each part.
    /// A part's target is its share of the goal's target, in proportion to the new cards it has.
    /// Once a milestone's day has come, the report keeps it, with the new cards there were on the
    /// day and whether it was met.
    ///
    /// The dates must be in order and before [`Self::learned_by`], and the targets must not get
    /// easier from one to the next.
    #[serde(default)]
    pub milestones: Vec<GoalMilestone>,
    /// The plan for the goal, in Markdown, as in what to study each day and what to do when:
    /// `spares goal --notes` prints it, and the web app shows it with the goal. Unset by default.
    #[serde(default)]
    pub notes: Option<String>,
    /// [`Self::query`] compiled to the SQL of its card ids, by [`SparesExternalConfig::validate`].
    #[serde(skip)]
    pub(crate) query_sql: String,
    /// [`Self::parts`] compiled likewise, in order.
    #[serde(skip)]
    pub(crate) part_sqls: Vec<String>,
}

/// One of [`Goal::milestones`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GoalMilestone {
    /// The day, as `2027-01-07` (quoted or not). The milestone is due when that day starts (at
    /// [`SparesExternalConfig::day_starts_at`]), like [`Goal::date`].
    #[serde(deserialize_with = "toml_date::deserialize")]
    pub date: NaiveDate,
    /// The most cards of the goal that should still be new then, suspended ones not counted. For
    /// 70% of 1507 new cards learned, `452`.
    pub new_left: u32,
    /// What to do on the day, as in `note = "Re-optimize FSRS"`, shown with the milestone.
    #[serde(default)]
    pub note: Option<String>,
}

/// A date in the settings written either as a TOML date, `2027-05-01`, or as a string,
/// `"2027-05-01"`.
mod toml_date {
    use chrono::NaiveDate;
    use serde::Deserialize;
    use serde::Deserializer;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Text(String),
        Toml(toml_edit::Datetime),
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<NaiveDate, D::Error> {
        let text = match Written::deserialize(deserializer)? {
            Written::Text(text) => text,
            Written::Toml(datetime) if datetime.time.is_none() && datetime.offset.is_none() => {
                datetime.to_string()
            }
            Written::Toml(datetime) => {
                return Err(serde::de::Error::custom(format!(
                    "`{datetime}` must be a date alone, as in 2027-05-01"
                )));
            }
        };
        NaiveDate::parse_from_str(&text, "%Y-%m-%d").map_err(|e| {
            serde::de::Error::custom(format!("`{text}` is not a date like 2027-05-01: {e}"))
        })
    }

    pub(super) fn deserialize_option<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<NaiveDate>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Maybe {
            None(()),
            Text(String),
            Toml(toml_edit::Datetime),
        }
        let text = match Option::<Maybe>::deserialize(deserializer)? {
            None | Some(Maybe::None(())) => return Ok(None),
            Some(Maybe::Text(text)) => text,
            Some(Maybe::Toml(datetime)) if datetime.time.is_none() && datetime.offset.is_none() => {
                datetime.to_string()
            }
            Some(Maybe::Toml(datetime)) => {
                return Err(serde::de::Error::custom(format!(
                    "`{datetime}` must be a date alone, as in 2027-05-01"
                )));
            }
        };
        NaiveDate::parse_from_str(&text, "%Y-%m-%d")
            .map(Some)
            .map_err(|e| {
                serde::de::Error::custom(format!("`{text}` is not a date like 2027-05-01: {e}"))
            })
    }

    pub(super) fn deserialize_set<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<std::collections::HashSet<NaiveDate>, D::Error> {
        let items = Vec::<Written>::deserialize(deserializer)?;
        items
            .into_iter()
            .map(|written| {
                let text = match written {
                    Written::Text(text) => text,
                    Written::Toml(datetime)
                        if datetime.time.is_none() && datetime.offset.is_none() =>
                    {
                        datetime.to_string()
                    }
                    Written::Toml(datetime) => {
                        return Err(serde::de::Error::custom(format!(
                            "`{datetime}` must be a date alone, as in 2027-05-01"
                        )));
                    }
                };
                NaiveDate::parse_from_str(&text, "%Y-%m-%d").map_err(|e| {
                    serde::de::Error::custom(format!("`{text}` is not a date like 2027-05-01: {e}"))
                })
            })
            .collect()
    }
}

impl Goal {
    /// [`Self::learned_by`], or [`Self::date`].
    pub fn learned_by(&self) -> NaiveDate {
        self.learned_by.unwrap_or(self.date)
    }

    /// The SQL of the ids of the cards of the part at `index` of [`Self::parts`]: the goal's
    /// cards that the part's search also finds. The whole goal's for an index it doesn't have.
    /// Empty until the settings are validated.
    pub(crate) fn part_sql(&self, index: usize) -> String {
        match self.part_sqls.get(index) {
            Some(part_sql) if !self.query_sql.is_empty() => format!(
                "SELECT id FROM card WHERE id IN ({}) AND id IN ({part_sql})",
                self.query_sql
            ),
            _ => self.query_sql.clone(),
        }
    }
}

/// The search of the cards of the goal `name`, or of its part `part`, as in `goal=may-exam` or
/// `goal="may-exam/prob 1"`: short, and always the goal's settings of the moment.
pub fn goal_search(name: &str, part: Option<&str>) -> String {
    let value = match part {
        Some(part) => format!("{name}/{part}"),
        None => name.to_string(),
    };
    let plain = value.chars().next().is_some_and(char::is_alphabetic)
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if plain {
        format!("goal={value}")
    } else {
        format!(
            "goal=\"{}\"",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        )
    }
}

impl Default for SparesExternalConfig {
    fn default() -> Self {
        Self {
            maximum_interval: Duration::days(180),
            minimum_interval: Duration::days(2),
            new_cards_daily_limit: 20,
            reviews_daily_limit: u32::MAX,
            new_cards_ignore_review_limit: false,
            day_starts_at: 4,
            time_zone: None,
            maximum_answer_time: None,
            marked_tag_name: "marked".to_string(),
            private_tag_name: "private".to_string(),
            learning_steps: vec![Duration::minutes(1), Duration::minutes(10)],
            relearning_steps: vec![Duration::minutes(10)],
            fsrs_minimum_interval: Duration::minutes(1),
            fsrs_maximum_same_day_reviews: 5,
            fsrs_parameters: Vec::new(),
            fsrs_parameters_fitted_at: None,
            fsrs_parameters_review_count: None,
            auto_optimize: false,
            fsrs_optimizer_ignore_reviews_before: None,
            load_balance: true,
            disperse_siblings: true,
            reschedule_moved_cards: false,
            easy_days: EasyDaysConfig::default(),
            queue: QueueConfig::default(),
            leech: LeechConfig::default(),
            statistics: StatisticsConfig::default(),
            parser: ParserConfig::default(),
            image_occlusion: ImageOcclusionConfig::default(),
            overlapper: OverlapperConfig::default(),
            set_card_due_date_duration: Duration::weeks(1),
            sync: SyncConfig::default(),
            render_browser_parsers: true,
            audio_player: if cfg!(target_os = "macos") {
                "afplay"
            } else {
                "mpv --no-video"
            }
            .to_string(),
            tts_command: None,
            goals: IndexMap::new(),
            web: serde_json::Map::new(),
            read_schedule: None,
        }
    }
}

impl SparesExternalConfig {
    /// Checks [`Self::goals`], and compiles their queries.
    fn validate_goals(&mut self) -> Result<(), String> {
        let compile_config = self.clone();
        let compile = |key: &str, query: &str| {
            if query.trim().is_empty() {
                return Err(format!("`{key}` must not be empty."));
            }
            crate::search::evaluator::Evaluator::new(query)
                .card_ids_sql(&compile_config)
                .map_err(|e| format!("`{key}`: {e}"))
        };
        for (name, goal) in &mut self.goals {
            let key = |setting: &str| format!("goals.{name}.{setting}");
            goal.query_sql = compile(&key("query"), &goal.query)?;
            goal.part_sqls = goal
                .parts
                .iter()
                .map(|(part, query)| compile(&key(&format!("parts.{part}")), query))
                .collect::<Result<_, _>>()?;
            if goal.learned_by() > goal.date {
                return Err(format!(
                    "`{}` must not be after `{}`.",
                    key("learned_by"),
                    key("date")
                ));
            }
            if let Some(retention) = goal.retention
                && !(retention > 0.0 && retention < 1.0)
            {
                return Err(format!(
                    "`{}` must be between 0 and 1, as in 0.95, not {retention}.",
                    key("retention")
                ));
            }
            for (index, milestone) in goal.milestones.iter().enumerate() {
                let key = key(&format!("milestones[{index}]"));
                if milestone.date >= goal.learned_by() {
                    return Err(format!(
                        "`{key}` is on {}, which must be before `goals.{name}.learned_by` ({}).",
                        milestone.date,
                        goal.learned_by()
                    ));
                }
                if let Some(previous) = index.checked_sub(1).map(|i| &goal.milestones[i]) {
                    if milestone.date <= previous.date {
                        return Err(format!(
                            "`{key}` is on {}, which must be after the milestone before it ({}).",
                            milestone.date, previous.date
                        ));
                    }
                    if milestone.new_left > previous.new_left {
                        return Err(format!(
                            "`{key}` leaves {} cards new, more than the milestone before it ({}): \
                             a later milestone must not be easier.",
                            milestone.new_left, previous.new_left
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Checks [`QueueConfig::presets`], and compiles their queries.
    fn validate_presets(&mut self) -> Result<(), String> {
        // A preset's query is compiled with the config it is in, for the fields that read it.
        let compile_config = self.clone();
        for (name, preset) in &mut self.queue.presets {
            let key = |setting: &str| format!("queue.presets.{name}.{setting}");
            if preset.tags.is_empty() && preset.query.is_none() {
                return Err(format!(
                    "`{}` must list at least one tag, or `{}` be set, or the preset applies to no \
                     card.",
                    key("tags"),
                    key("query")
                ));
            }
            preset.query_sql = match &preset.query {
                Some(query) if query.trim().is_empty() => {
                    return Err(format!("`{}` must not be empty.", key("query")));
                }
                Some(query) => Some(
                    crate::search::evaluator::Evaluator::new(query)
                        .card_ids_sql(&compile_config)
                        .map_err(|e| format!("`{}`: {e}", key("query")))?,
                ),
                None => None,
            };
            if preset.tags.iter().any(|tag| tag.trim().is_empty()) {
                return Err(format!("`{}` must not have empty tags.", key("tags")));
            }
            for (setting, steps) in [
                ("learning_steps", &preset.learning_steps),
                ("relearning_steps", &preset.relearning_steps),
            ] {
                if let Some(steps) = steps {
                    validate_steps(&key(setting), steps)?;
                }
            }
            validate_read_schedule(preset, &key)?;
        }
        Ok(())
    }

    /// `bury_new_siblings = "unless_blocking"` only means something when links hold new cards
    /// back: without [`QueueConfig::new_after_linked_notes`], it would bury every note's siblings,
    /// as `true` does.
    fn validate_unless_blocking(&self) -> Result<(), String> {
        if self.queue.new_after_linked_notes {
            return Ok(());
        }
        let top_level = (self.queue.bury_new_siblings == BuryNewSiblings::UnlessBlocking)
            .then(|| "queue.bury_new_siblings".to_string());
        let preset = || {
            self.queue.presets.iter().find_map(|(name, preset)| {
                (preset.bury_new_siblings == Some(BuryNewSiblings::UnlessBlocking))
                    .then(|| format!("queue.presets.{name}.bury_new_siblings"))
            })
        };
        match top_level.or_else(preset) {
            Some(key) => Err(format!(
                "`{key} = \"unless_blocking\"` needs `queue.new_after_linked_notes = true`: \
                 without it no note holds others back, so it buries every note's siblings, as \
                 `true` does."
            )),
            None => Ok(()),
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn validate(&mut self) -> Result<(), String> {
        if self.maximum_interval <= Duration::zero() {
            return Err("`maximum_interval` must be more than 0 seconds.".to_string());
        }
        if self.minimum_interval < Duration::zero() {
            return Err("`minimum_interval` must not be negative.".to_string());
        }
        if self.minimum_interval > self.maximum_interval {
            return Err("`minimum_interval` must not exceed `maximum_interval`.".to_string());
        }
        if self.set_card_due_date_duration <= Duration::zero() {
            return Err("`set_card_due_date_duration` must be more than 0 seconds.".to_string());
        }
        validate_steps("learning_steps", &self.learning_steps)?;
        validate_steps("relearning_steps", &self.relearning_steps)?;
        if self.fsrs_minimum_interval < Duration::seconds(1) {
            return Err("`fsrs_minimum_interval` must be at least 1 second.".to_string());
        }
        if self.day_starts_at > 23 {
            return Err(format!(
                "`day_starts_at` must be an hour from 0 to 23, not {}.",
                self.day_starts_at
            ));
        }
        if let Some(name) = &self.time_zone {
            Zone::parse(Some(name), self.day_starts_at).map_err(|e| format!("`time_zone`: {e}"))?;
        }
        self.validate_presets()?;
        self.validate_unless_blocking()?;
        self.validate_goals()?;
        if self
            .maximum_answer_time
            .is_some_and(|maximum| maximum <= Duration::zero())
        {
            return Err("`maximum_answer_time` must be more than 0 seconds.".to_string());
        }
        if self
            .queue
            .timebox
            .is_some_and(|timebox| timebox <= Duration::zero())
        {
            return Err("`queue.timebox` must be more than 0 seconds, or unset.".to_string());
        }
        if let Some(auto_advance) = &self.queue.auto_advance
            && (auto_advance.show_answer_after < Duration::zero()
                || auto_advance.rate_after < Duration::zero())
        {
            return Err(
                "`queue.auto_advance.show_answer_after` and `rate_after` must not be negative."
                    .to_string(),
            );
        }
        if self.queue.learn_ahead_limit < Duration::zero() {
            return Err("`queue.learn_ahead_limit` must not be negative.".to_string());
        }
        if !self.queue.linked_note_max_score.is_finite() || self.queue.linked_note_max_score < 0.0 {
            return Err(
                "`queue.linked_note_max_score` must be a non-negative finite number.".to_string(),
            );
        }
        for (name, value) in [
            ("marked_tag_name", self.marked_tag_name.as_str()),
            ("private_tag_name", self.private_tag_name.as_str()),
            ("leech.tag_name", self.leech.tag_name.as_str()),
            ("queue.tag_buried.tag", self.queue.tag_buried.tag.as_str()),
        ] {
            if value.trim().is_empty() || value.contains(char::is_whitespace) {
                return Err(format!(
                    "`{name}` must be a non-empty tag name without whitespace."
                ));
            }
        }
        if self.leech.action != LeechAction::None && self.leech.lapses_threshold == 0 {
            return Err(
                "`leech.lapses_threshold` must be at least 1 (set `leech.action = \"none\"` to disable)."
                    .to_string(),
            );
        }
        if self.statistics.mature_threshold_days == 0 {
            return Err("`statistics.mature_threshold_days` must be at least 1.".to_string());
        }
        let io = &self.image_occlusion;
        if !(0.05..=1.0).contains(&io.cloze_hint_fill) {
            return Err(
                "`image_occlusion.cloze_hint_fill` must be between 0.05 and 1.0.".to_string(),
            );
        }
        if !(0.0..=1.0).contains(&io.cloze_emphasis_fill_opacity) {
            return Err(
                "`image_occlusion.cloze_emphasis_fill_opacity` must be between 0.0 and 1.0."
                    .to_string(),
            );
        }
        if !(0.0 < io.cloze_hint_min_font_fraction
            && io.cloze_hint_min_font_fraction <= io.cloze_hint_max_font_fraction
            && io.cloze_hint_max_font_fraction <= 1.0)
        {
            return Err(
                "`image_occlusion.cloze_hint_min_font_fraction` and `max_font_fraction` must be in (0, 1] with min <= max."
                    .to_string(),
            );
        }
        if self.overlapper.prompts == 0 {
            return Err("`overlapper.prompts` must be at least 1.".to_string());
        }
        if let Some(replica) = self.sync.replica
            && replica > Replica::MAX
        {
            return Err(format!(
                "`sync.replica` must be between 0 and {}, not {replica}.",
                Replica::MAX
            ));
        }
        if let Some(url) = &self.sync.url
            && !(url.starts_with("http://") || url.starts_with("https://"))
        {
            return Err(format!(
                "`sync.url` must start with http:// or https://, not {url}."
            ));
        }
        if fsrs_rs::check_and_fill_parameters(&self.fsrs_parameters).is_err() {
            return Err(format!(
                "`fsrs_parameters` must be empty or 17, 19, 21 or 34 finite numbers, not {} values.",
                self.fsrs_parameters.len()
            ));
        }
        for (weekday, workload_percentage) in &self.easy_days.days_to_workload_percentage {
            if !workload_percentage.is_finite() || !(&0_f64..=&1.).contains(&workload_percentage) {
                return Err(format!(
                    "{:?}'s workload percentage must be between 0% (0.0) and 100% (1.0).",
                    weekday
                ));
            }
        }
        let total: f64 = EasyDaysConfig::ALL_WEEKDAYS
            .iter()
            .map(|day| {
                self.easy_days
                    .days_to_workload_percentage
                    .get(day)
                    .copied()
                    .unwrap_or(1.0)
            })
            .sum();
        if total.abs() < ALLOWED_F64_ERROR {
            return Err("Each day cannot have 0 workload.".to_string());
        }
        Ok(())
    }
}

impl SparesExternalConfig {
    /// The zone days of study are counted in. See [`Zone::from_config`].
    pub(crate) fn zone(&self) -> Zone {
        Zone::from_config(self)
    }

    /// The times to recall and rate a card, capped as [`Self::maximum_answer_time`] says: as they
    /// are when it is unset.
    pub(crate) fn cap_answer_time(&self, recall: Duration, rate: Duration) -> (Duration, Duration) {
        let Some(maximum) = self.maximum_answer_time else {
            return (recall, rate);
        };
        let recall = recall.clamp(Duration::zero(), maximum);
        let rate = rate.clamp(Duration::zero(), maximum - recall);
        (recall, rate)
    }

    /// [`Self::maximum_answer_time`] in seconds.
    pub(crate) fn maximum_answer_seconds(&self) -> Option<i64> {
        self.maximum_answer_time
            .map(|maximum| maximum.num_seconds())
    }

    /// The settings a card of the preset at index `preset` of [`QueueConfig::presets`] is rated
    /// with: these, with the preset's steps and sibling burying in place of the top-level ones,
    /// and its [`read_schedule`](Self::read_schedule) if it is read-only. Borrowed when nothing
    /// changes, as for `None` (a card matching no preset).
    pub(crate) fn for_preset(&self, preset: Option<usize>) -> Cow<'_, Self> {
        let Some(preset) = preset
            .and_then(|index| self.queue.presets.get_index(index))
            .map(|(_, preset)| preset)
            .filter(|preset| preset.changes_rating())
        else {
            return Cow::Borrowed(self);
        };
        let mut config = self.clone();
        if let Some(steps) = &preset.learning_steps {
            config.learning_steps.clone_from(steps);
        }
        if let Some(steps) = &preset.relearning_steps {
            config.relearning_steps.clone_from(steps);
        }
        if let Some(bury) = preset.bury_new_siblings {
            config.queue.bury_new_siblings = bury;
        }
        if let Some(bury) = preset.bury_review_siblings {
            config.queue.bury_review_siblings = bury;
        }
        config.read_schedule = preset.read_schedule();
        Cow::Owned(config)
    }
}

/// Checks a preset's read-only intervals, as [`QueuePreset::read_only`] describes. `key` names
/// one of its settings.
fn validate_read_schedule(
    preset: &QueuePreset,
    key: &impl Fn(&str) -> String,
) -> Result<(), String> {
    if !preset.read_only {
        let set = [
            ("read_first_interval", preset.read_first_interval.is_some()),
            (
                "read_interval_factor",
                preset.read_interval_factor.is_some(),
            ),
            (
                "read_maximum_interval",
                preset.read_maximum_interval.is_some(),
            ),
        ];
        if let Some((setting, _)) = set.into_iter().find(|(_, set)| *set) {
            return Err(format!(
                "`{}` is only for read-only cards: set `{} = true` too.",
                key(setting),
                key("read_only")
            ));
        }
        return Ok(());
    }
    let schedule = preset.read_schedule().expect("read-only");
    if schedule.first_interval < Duration::hours(1) {
        return Err(format!(
            "`{}` must be at least an hour (3600 seconds).",
            key("read_first_interval")
        ));
    }
    if !(schedule.factor.is_finite() && schedule.factor >= 1.0) {
        return Err(format!(
            "`{}` must be at least 1, as in 2.5.",
            key("read_interval_factor")
        ));
    }
    if schedule.maximum_interval < schedule.first_interval {
        return Err(format!(
            "`{}` must not be shorter than the first interval.",
            key("read_maximum_interval")
        ));
    }
    Ok(())
}

/// Checks `steps`, the value of `name`, as [`SparesExternalConfig::learning_steps`] describes.
fn validate_steps(name: &str, steps: &[Duration]) -> Result<(), String> {
    if steps
        .iter()
        .any(|step| *step <= Duration::zero() || *step >= Duration::days(1))
    {
        return Err(format!(
            "Each of `{name}` must be longer than 0 seconds and shorter than a day. Longer \
             intervals are FSRS's to choose."
        ));
    }
    if !steps.is_sorted_by(|a, b| a < b) {
        return Err(format!("`{name}` must be in increasing order."));
    }
    Ok(())
}

pub(crate) async fn read_internal_config(pool: &SqlitePool) -> Result<SparesInternalConfig, Error> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT key, value FROM app_state WHERE key IN ('last_unburied', 'linked_notes_generated')",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;

    let defaults = SparesInternalConfig::default();
    let mut last_unburied = defaults.last_unburied;
    let mut linked_notes_generated = defaults.linked_notes_generated;

    for (key, value) in rows {
        match key.as_str() {
            "last_unburied" => {
                if let Ok(dt) = value.parse::<DateTime<Utc>>() {
                    last_unburied = dt;
                }
            }
            "linked_notes_generated" => {
                if let Ok(b) = value.parse::<bool>() {
                    linked_notes_generated = b;
                }
            }
            _ => {}
        }
    }

    Ok(SparesInternalConfig {
        last_unburied,
        linked_notes_generated,
    })
}

pub(crate) async fn write_internal_config(
    pool: &SqlitePool,
    config: &SparesInternalConfig,
) -> Result<(), Error> {
    let last_unburied = config.last_unburied.to_rfc3339();
    let linked_notes_generated = config.linked_notes_generated.to_string();
    sqlx::query(
        "INSERT INTO app_state (key, value) VALUES ('last_unburied', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(last_unburied)
    .execute(pool)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    sqlx::query(
        "INSERT INTO app_state (key, value) VALUES ('linked_notes_generated', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(linked_notes_generated)
    .execute(pool)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(())
}

pub fn get_external_config_file() -> PathBuf {
    collection::paths().config_file()
}

/// When and to how many reviews FSRS parameters were fitted: `fsrs_parameters_fitted_at` and
/// `fsrs_parameters_review_count`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct FittedAt {
    pub date: NaiveDate,
    pub review_count: usize,
}

/// Sets `fsrs_parameters` in the collection's settings, with when they were fitted (or, for
/// `None`, without it, as parameters not fitted here), leaving the rest of them, comments
/// included, as they are. Not logged as a settings change: the `OptimizeScheduler` event that
/// does this is.
pub(crate) async fn write_fsrs_parameters(
    db: &SqlitePool,
    parameters: &[f32],
    fitted: Option<FittedAt>,
) -> Result<(), Error> {
    crate::settings::edit(db, false, |doc| {
        set_fsrs_parameters(doc, parameters, fitted);
        Ok(())
    })
    .await?;
    Ok(())
}

fn set_fsrs_parameters(doc: &mut DocumentMut, parameters: &[f32], fitted: Option<FittedAt>) {
    // Through the shortest decimal that reads back as the same `f32`, so that `0.212` is not
    // written as `0.21199999749660492`.
    let array = parameters
        .iter()
        .map(|parameter| parameter.to_string().parse::<f64>().unwrap())
        .collect::<toml_edit::Array>();
    // Top-level keys must come before the first table, which `insert` takes care of.
    doc.insert("fsrs_parameters", toml_edit::value(array));
    if let Some(fitted) = fitted {
        // A string, like `fsrs_optimizer_ignore_reviews_before`
        doc.insert(
            "fsrs_parameters_fitted_at",
            toml_edit::value(fitted.date.to_string()),
        );
        doc.insert(
            "fsrs_parameters_review_count",
            toml_edit::value(i64::try_from(fitted.review_count).unwrap_or(i64::MAX)),
        );
    } else {
        doc.remove("fsrs_parameters_fitted_at");
        doc.remove("fsrs_parameters_review_count");
    }
}

/// Adds `dates` to `easy_days.specific_dates` in the collection's settings, leaving the rest of
/// them, comments included, as they are. Dates already there are not repeated.
pub(crate) async fn add_specific_easy_dates(
    db: &SqlitePool,
    dates: &[NaiveDate],
) -> Result<(), Error> {
    crate::settings::edit(db, false, |doc| with_specific_easy_dates(doc, dates)).await?;
    Ok(())
}

fn with_specific_easy_dates(doc: &mut DocumentMut, dates: &[NaiveDate]) -> Result<(), Error> {
    let invalid = |e: String| Error::Library(LibraryError::InvalidConfig(e));
    let easy_days = doc
        .entry("easy_days")
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()
        .ok_or_else(|| invalid("`easy_days` is not a table".to_string()))?;
    let specific_dates = easy_days
        .entry("specific_dates")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| invalid("`easy_days.specific_dates` is not an array".to_string()))?;
    for date in dates {
        let date = date.to_string();
        if !specific_dates.iter().any(|d| d.as_str() == Some(&date)) {
            specific_dates.push(date);
        }
    }
    Ok(())
}

// The `toml_edit` package was used in place of `confy` since `confy` does not support default values when serializing. For example, if a user had an existing config file and then `spares` was changed to add a new config key, deserialization would fail since a key was missing and not defaulted.
///
/// The collection's settings (see [`crate::settings`]) with this machine's `config.toml` over
/// them. Neither need exist: what neither sets has its default.
///
/// Unknown keys in `config.toml` are always rejected. Unknown keys in synced `collection_settings`
/// (e.g. written by a newer minor version of spares) are ignored with a warning when reading so an
/// older host or device keeps working, while `spares_core::settings::validate` still rejects them
/// on edits.
pub fn read_external_config() -> Result<SparesExternalConfig, Error> {
    let config_file_path = get_external_config_file();
    let file = if is_file(&config_file_path) {
        Some(read_to_string(&config_file_path).map_err(|e| Error::Io {
            description: format!("Failed to read {}.", config_file_path.display()),
            source: e,
        })?)
    } else {
        None
    };
    let Some(collection) = crate::settings::cached() else {
        #[cfg(target_family = "wasm")]
        {
            return parse_device_config(file.as_deref().unwrap_or_default());
        }
        #[cfg(not(target_family = "wasm"))]
        {
            return parse_named(file.as_deref().unwrap_or_default(), "config.toml");
        }
    };
    let name = "the settings (the collection's, with config.toml over them)";
    let effective = crate::settings::effective_text(file.as_deref())?;
    match parse_named(&effective, name) {
        Ok(config) => Ok(config),
        Err(first_err) => {
            // On native, validate this machine's `config.toml` strictly on its own so typos there
            // are never masked by forward-compatible handling of synced `collection_settings`.
            // On WASM, `config.toml` is delivered by the host via `GET /api/sync/config`, so
            // tolerate unknown future `LOCAL_KEYS` from a newer server.
            #[cfg_attr(
                target_family = "wasm",
                expect(clippy::manual_map, reason = "the native branch returns early instead")
            )]
            let local_cleaned = match file.as_deref() {
                Some(file) => {
                    #[cfg(target_family = "wasm")]
                    {
                        Some(
                            strip_unknown_collection_keys(file).unwrap_or_else(|| file.to_string()),
                        )
                    }
                    #[cfg(not(target_family = "wasm"))]
                    {
                        parse_named(file, "config.toml")?;
                        Some(file.to_string())
                    }
                }
                None => None,
            };
            let collection_cleaned = strip_unknown_collection_keys(&collection);
            if collection_cleaned.is_none() && local_cleaned.as_deref() == file.as_deref() {
                return Err(first_err);
            }
            let stripped = collection_cleaned.unwrap_or_else(|| collection.to_string());
            let effective = match local_cleaned.as_deref() {
                Some(file) => {
                    let local = crate::settings::parse_document(file, "config.toml")?;
                    crate::settings::overlay(&stripped, &local)?
                }
                None => stripped,
            };
            parse_named(&effective, name)
        }
    }
}

#[cfg(target_family = "wasm")]
fn parse_device_config(file: &str) -> Result<SparesExternalConfig, Error> {
    parse_forward_compatible(file, "config.toml")
}

/// Path segment inside a TOML document, including array-of-tables and inline-table array indices.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum TomlPathStep {
    Key(String),
    Index(usize),
}

impl TomlPathStep {
    fn display_path(path: &[Self]) -> String {
        let mut out = String::new();
        for step in path {
            match step {
                Self::Key(k) => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(k);
                }
                Self::Index(i) => {
                    out.push('[');
                    out.push_str(&i.to_string());
                    out.push(']');
                }
            }
        }
        out
    }
}

/// An entry removed while making TOML forward-compatible with a newer version of Spares.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StrippedEntry {
    path: Vec<TomlPathStep>,
    /// `true` when the key itself is unknown (`unknown field`), `false` when its value is an
    /// unrecognized enum variant (`unknown variant`).
    is_unknown_field: bool,
}

/// Removes keys and unknown enum variants in TOML that this version of `SparesExternalConfig` does
/// not recognize, returning `Some((cleaned, stripped))` if at least one entry was removed.
fn strip_unknown_toml_entries(collection_text: &str) -> Option<(String, Vec<StrippedEntry>)> {
    const MAX_STRIPPED_KEYS: usize = 64;
    let mut current = collection_text.to_string();
    let mut stripped = Vec::new();
    for _ in 0..MAX_STRIPPED_KEYS {
        let Err(err) = toml_edit::de::from_str::<SparesExternalConfig>(&current) else {
            return (!stripped.is_empty()).then_some((current, stripped));
        };
        let mut doc = current.parse::<DocumentMut>().ok()?;
        let entry = if let Some(unknown) = extract_unknown_field(err.message()) {
            let path = remove_unknown_key(&mut doc, unknown, err.span().as_ref())?;
            log::warn!(
                "Ignoring unknown collection setting `{}` (written by a newer version of spares)",
                TomlPathStep::display_path(&path)
            );
            StrippedEntry {
                path,
                is_unknown_field: true,
            }
        } else {
            let variant = extract_unknown_variant(err.message())?;
            let path = remove_entry_for_variant(&mut doc, variant, err.span().as_ref())?;
            log::warn!(
                "Ignoring unknown enum value for collection setting `{}` (written by a newer \
                 version of spares)",
                TomlPathStep::display_path(&path)
            );
            StrippedEntry {
                path,
                is_unknown_field: false,
            }
        };
        current = doc.to_string();
        stripped.push(entry);
    }
    None
}

/// Removes keys and unknown enum variants in synced `collection_settings` TOML that this version
/// of `SparesExternalConfig` does not recognize, returning `Some(cleaned)` if at least one entry
/// was removed.
fn strip_unknown_collection_keys(collection_text: &str) -> Option<String> {
    strip_unknown_toml_entries(collection_text).map(|(cleaned, _)| cleaned)
}

/// Parses TOML tolerating unknown future fields and unknown future enum variants (for sync merges
/// and host-delivered WASM device config).
pub(crate) fn parse_forward_compatible(
    file_contents: &str,
    name: &str,
) -> Result<SparesExternalConfig, Error> {
    match parse_named(file_contents, name) {
        Ok(config) => Ok(config),
        Err(first_err) => match strip_unknown_collection_keys(file_contents) {
            Some(cleaned) => parse_named(&cleaned, name),
            None => Err(first_err),
        },
    }
}

/// Strips only unknown fields/variants from `after` that already existed in `before`, then
/// validates the result strictly.
///
/// This lets a `v1.0` replica edit settings (for example `[web]` toggles, `optimize --apply`, or
/// `PUT /api/settings`) after a `v1.1+` replica has synced newer keys into `collection_settings`,
/// while still rejecting any *new* typo introduced in `after`. Returns the cleaned text (with only
/// pre-existing unknown entries removed) for optional overlay validation with `config.toml`.
pub(crate) fn validate_preserving_existing_unknowns(
    before: &str,
    after: &str,
    name: &str,
) -> Result<String, Error> {
    match parse_named(after, name) {
        Ok(_) => Ok(after.to_string()),
        Err(first_err) => {
            let Some((_, before_entries)) = strip_unknown_toml_entries(before) else {
                return Err(first_err);
            };
            let before_doc = before.parse::<DocumentMut>().ok();
            let Some((cleaned_after, after_entries)) = strip_unknown_toml_entries(after) else {
                return Err(first_err);
            };
            let after_doc = after.parse::<DocumentMut>().ok();
            let all_preexisting = after_entries.iter().all(|entry| {
                if !before_entries.contains(entry) {
                    return false;
                }
                if entry.is_unknown_field {
                    return true;
                }
                // For an unknown enum variant, allow it only if its value was preserved unchanged
                // from `before` (so editing a known enum setting to a typo is still rejected).
                match (&before_doc, &after_doc) {
                    (Some(b), Some(a)) => {
                        let b_val = value_str_at_toml_path(b, &entry.path);
                        let a_val = value_str_at_toml_path(a, &entry.path);
                        b_val.is_some() && b_val == a_val
                    }
                    _ => false,
                }
            });
            if !all_preexisting {
                return Err(first_err);
            }
            parse_named(&cleaned_after, name)?;
            Ok(cleaned_after)
        }
    }
}

fn extract_unknown_field(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("unknown field `")?;
    let end = rest.find('`')?;
    Some(&rest[..end])
}

fn extract_unknown_variant(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("unknown variant `")?;
    let end = rest.find('`')?;
    Some(&rest[..end])
}

fn span_distance(
    err_span: Option<&std::ops::Range<usize>>,
    key_span: Option<std::ops::Range<usize>>,
    item_span: Option<std::ops::Range<usize>>,
) -> (u8, usize) {
    match err_span {
        Some(es) => {
            if let Some(ks) = key_span {
                if ks.start <= es.start && es.end <= ks.end {
                    return (0, es.start.abs_diff(ks.start));
                }
                return (1, es.start.abs_diff(ks.start));
            }
            if let Some(is) = item_span {
                if is.start <= es.start && es.end <= is.end {
                    return (2, es.start.abs_diff(is.start));
                }
                return (3, es.start.abs_diff(is.start));
            }
            (4, usize::MAX / 2)
        }
        None => (4, usize::MAX / 2),
    }
}

/// Removes the key `target` in `doc` whose span matches `err_span`, searching through tables,
/// inline tables, arrays of tables, and arrays of inline tables.
fn remove_unknown_key(
    doc: &mut DocumentMut,
    target: &str,
    err_span: Option<&std::ops::Range<usize>>,
) -> Option<Vec<TomlPathStep>> {
    fn search_table(
        table: &dyn toml_edit::TableLike,
        target: &str,
        err_span: Option<&std::ops::Range<usize>>,
        prefix: &mut Vec<TomlPathStep>,
        best: &mut Option<((u8, usize), Vec<TomlPathStep>)>,
    ) {
        for (key, item) in table.iter() {
            let name = key.to_string();
            prefix.push(TomlPathStep::Key(name.clone()));
            if name == target {
                let score = span_distance(
                    err_span,
                    table.key(&name).and_then(toml_edit::Key::span),
                    item.span(),
                );
                if best.as_ref().is_none_or(|(d, _)| score < *d) {
                    *best = Some((score, prefix.clone()));
                }
            }
            search_item(item, target, err_span, prefix, best);
            prefix.pop();
        }
    }

    fn search_item(
        item: &toml_edit::Item,
        target: &str,
        err_span: Option<&std::ops::Range<usize>>,
        prefix: &mut Vec<TomlPathStep>,
        best: &mut Option<((u8, usize), Vec<TomlPathStep>)>,
    ) {
        if let Some(child) = item.as_table_like() {
            search_table(child, target, err_span, prefix, best);
        } else if let Some(aot) = item.as_array_of_tables() {
            for (idx, table) in aot.iter().enumerate() {
                prefix.push(TomlPathStep::Index(idx));
                search_table(table, target, err_span, prefix, best);
                prefix.pop();
            }
        } else if let Some(arr) = item.as_array() {
            for (idx, val) in arr.iter().enumerate() {
                if let Some(inline) = val.as_inline_table() {
                    prefix.push(TomlPathStep::Index(idx));
                    search_table(inline, target, err_span, prefix, best);
                    prefix.pop();
                }
            }
        }
    }

    let mut best = None;
    search_table(doc.as_table(), target, err_span, &mut Vec::new(), &mut best);
    let (_, path) = best?;
    remove_at_toml_path(doc, &path)?;
    Some(path)
}

/// Removes the leaf key/value entry whose span or string value matches an unknown enum variant
/// written by a newer Spares version.
fn remove_entry_for_variant(
    doc: &mut DocumentMut,
    variant: &str,
    err_span: Option<&std::ops::Range<usize>>,
) -> Option<Vec<TomlPathStep>> {
    fn score_leaf(
        err_span: Option<&std::ops::Range<usize>>,
        key_span: Option<std::ops::Range<usize>>,
        item: &toml_edit::Item,
        variant: &str,
    ) -> Option<(u8, usize)> {
        let val_matches = item.as_value().and_then(|v| v.as_str()) == Some(variant)
            || item
                .as_array()
                .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(variant)));
        if let Some(es) = err_span {
            if let Some(is) = item.span()
                && is.start <= es.start
                && es.end <= is.end
            {
                return Some((u8::from(!val_matches), is.end - is.start));
            }
            if let Some(ref ks) = key_span
                && ks.start <= es.start
                && es.end <= ks.end
            {
                return Some((u8::from(!val_matches), ks.end - ks.start));
            }
            if val_matches {
                let dist = item
                    .span()
                    .or(key_span)
                    .map_or(usize::MAX / 2, |s| es.start.abs_diff(s.start));
                return Some((2, dist));
            }
            return None;
        }
        val_matches.then_some((3, 0))
    }

    fn search_table(
        table: &dyn toml_edit::TableLike,
        variant: &str,
        err_span: Option<&std::ops::Range<usize>>,
        prefix: &mut Vec<TomlPathStep>,
        best: &mut Option<((u8, usize), Vec<TomlPathStep>)>,
    ) {
        for (key, item) in table.iter() {
            let name = key.to_string();
            let key_span = table.key(&name).and_then(toml_edit::Key::span);
            prefix.push(TomlPathStep::Key(name));
            if let Some(child) = item.as_table_like() {
                search_table(child, variant, err_span, prefix, best);
            } else if let Some(aot) = item.as_array_of_tables() {
                for (idx, child) in aot.iter().enumerate() {
                    prefix.push(TomlPathStep::Index(idx));
                    search_table(child, variant, err_span, prefix, best);
                    prefix.pop();
                }
            } else if let Some(arr) = item.as_array() {
                let mut has_inline_table = false;
                for (idx, val) in arr.iter().enumerate() {
                    if let Some(inline) = val.as_inline_table() {
                        has_inline_table = true;
                        prefix.push(TomlPathStep::Index(idx));
                        search_table(inline, variant, err_span, prefix, best);
                        prefix.pop();
                    }
                }
                if !has_inline_table
                    && let Some(score) = score_leaf(err_span, key_span, item, variant)
                    && best.as_ref().is_none_or(|(d, _)| score < *d)
                {
                    *best = Some((score, prefix.clone()));
                }
            } else if let Some(score) = score_leaf(err_span, key_span, item, variant)
                && best.as_ref().is_none_or(|(d, _)| score < *d)
            {
                *best = Some((score, prefix.clone()));
            }
            prefix.pop();
        }
    }

    let mut best = None;
    search_table(
        doc.as_table(),
        variant,
        err_span,
        &mut Vec::new(),
        &mut best,
    );
    let (_, path) = best?;
    remove_at_toml_path(doc, &path)?;
    Some(path)
}

fn value_str_at_toml_path(doc: &DocumentMut, path: &[TomlPathStep]) -> Option<String> {
    fn walk_item(item: &toml_edit::Item, rest: &[TomlPathStep]) -> Option<String> {
        let Some((first, tail)) = rest.split_first() else {
            return item.as_value().map(|v| v.to_string().trim().to_string());
        };
        match first {
            TomlPathStep::Key(k) => walk_item(item.as_table_like()?.get(k)?, tail),
            TomlPathStep::Index(i) => {
                if let Some(aot) = item.as_array_of_tables() {
                    let table = aot.get(*i)?;
                    let (TomlPathStep::Key(k), tail2) = tail.split_first()? else {
                        return None;
                    };
                    walk_item(table.get(k)?, tail2)
                } else if let Some(arr) = item.as_array() {
                    let val = arr.get(*i)?;
                    walk_value(val, tail)
                } else {
                    None
                }
            }
        }
    }

    fn walk_value(val: &toml_edit::Value, rest: &[TomlPathStep]) -> Option<String> {
        let Some((first, tail)) = rest.split_first() else {
            return Some(val.to_string().trim().to_string());
        };
        match first {
            TomlPathStep::Key(k) => walk_value(val.as_inline_table()?.get(k)?, tail),
            TomlPathStep::Index(i) => walk_value(val.as_array()?.get(*i)?, tail),
        }
    }

    let (TomlPathStep::Key(first), rest) = path.split_first()? else {
        return None;
    };
    walk_item(doc.get(first)?, rest)
}

fn remove_at_toml_path(doc: &mut DocumentMut, path: &[TomlPathStep]) -> Option<()> {
    fn remove_in_table(table: &mut dyn toml_edit::TableLike, path: &[TomlPathStep]) -> Option<()> {
        let (first, rest) = path.split_first()?;
        let TomlPathStep::Key(key) = first else {
            return None;
        };
        if rest.is_empty() {
            table.remove(key)?;
            return Some(());
        }
        let item = table.get_mut(key)?;
        remove_in_item(item, rest)
    }

    fn remove_in_item(item: &mut toml_edit::Item, path: &[TomlPathStep]) -> Option<()> {
        if let Some(table) = item.as_table_like_mut() {
            return remove_in_table(table, path);
        }
        let (TomlPathStep::Index(idx), rest) = path.split_first()? else {
            return None;
        };
        if let Some(aot) = item.as_array_of_tables_mut() {
            let table = aot.get_mut(*idx)?;
            return remove_in_table(table, rest);
        }
        if let Some(arr) = item.as_array_mut() {
            let inline = arr.get_mut(*idx)?.as_inline_table_mut()?;
            return remove_in_table(inline, rest);
        }
        None
    }

    // Fast path for pure key paths (preserves empty-table pruning in `settings::set_item`).
    if path.iter().all(|s| matches!(s, TomlPathStep::Key(_))) {
        let keys: Vec<String> = path
            .iter()
            .filter_map(|s| match s {
                TomlPathStep::Key(k) => Some(k.clone()),
                TomlPathStep::Index(_) => None,
            })
            .collect();
        crate::settings::set_item(doc, &keys, None);
        return Some(());
    }

    remove_in_table(doc.as_table_mut(), path)
}

/// Parse and validate collection settings without opening or modifying the collection.
pub fn parse_external_config(file_contents: &str) -> Result<SparesExternalConfig, Error> {
    parse_named(file_contents, "config.toml")
}

/// [`parse_external_config`], naming the text `name` in an error.
pub(crate) fn parse_named(file_contents: &str, name: &str) -> Result<SparesExternalConfig, Error> {
    let mut config: SparesExternalConfig = toml_edit::de::from_str(file_contents).map_err(|e| {
        let line = e.span().map(|span| {
            file_contents[..file_contents.floor_char_boundary(span.start)]
                .bytes()
                .filter(|b| *b == b'\n')
                .count()
                + 1
        });
        let message = match line {
            Some(line) => format!("{name} line {line}: {}", e.message()),
            None => e.message().to_owned(),
        };
        Error::Library(LibraryError::InvalidConfig(message))
    })?;
    let () = &mut config
        .validate()
        .map_err(|x| Error::Library(LibraryError::InvalidConfig(x)))?;
    Ok(config)
}

/// The `config.toml` a device gets from its host (`GET /api/sync/config`), made from the host's
/// (`contents`): its settings for this machine (see [`crate::settings::LOCAL_KEYS`]) but the
/// `[sync]` table, which only means something on the host, with `render_browser_parsers = false`,
/// since a device compiles those parsers' cards itself. The collection's settings come with the
/// sync instead.
pub fn server_config(contents: &str) -> Result<String, Error> {
    let mut doc = crate::settings::local_part(contents)?;
    doc.remove("sync");
    doc.insert("render_browser_parsers", toml_edit::value(false));
    Ok(doc.to_string())
}

/// `contents` (a `config.toml`) with these keys of its `[sync]` table set, leaving the rest of the
/// file, comments included, as it is. The table is added if it is missing.
pub fn set_sync_values(
    contents: &str,
    values: impl IntoIterator<Item = (&'static str, toml_edit::Value)>,
) -> Result<String, Error> {
    let mut doc = contents
        .parse::<DocumentMut>()
        .map_err(|e| Error::Library(LibraryError::InvalidConfig(e.to_string())))?;
    let sync = doc
        .entry("sync")
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()
        .ok_or_else(|| {
            Error::Library(LibraryError::InvalidConfig(
                "`sync` is not a table".to_string(),
            ))
        })?;
    for (key, value) in values {
        sync.insert(key, toml_edit::Item::Value(value));
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fsrs_written(text: &str, parameters: &[f32], fitted: Option<FittedAt>) -> String {
        let mut doc = text.parse::<DocumentMut>().unwrap();
        set_fsrs_parameters(&mut doc, parameters, fitted);
        doc.to_string()
    }

    fn easy_written(text: &str, dates: &[NaiveDate]) -> Result<String, Error> {
        let mut doc = text.parse::<DocumentMut>().unwrap();
        with_specific_easy_dates(&mut doc, dates)?;
        Ok(doc.to_string())
    }

    #[test]
    fn ignore_reviews_before_is_a_quoted_date() {
        let config = parse("fsrs_optimizer_ignore_reviews_before = \"2026-01-31\"\n");
        assert_eq!(
            config.fsrs_optimizer_ignore_reviews_before,
            NaiveDate::from_ymd_opt(2026, 1, 31)
        );
        assert_eq!(parse("").fsrs_optimizer_ignore_reviews_before, None);
    }

    #[test]
    fn timebox_is_in_seconds_and_unset_by_default() {
        assert_eq!(parse("").queue.timebox, None);
        assert_eq!(
            parse("[queue]\ntimebox = 900\n").queue.timebox,
            Some(Duration::minutes(15))
        );
        let mut config: SparesExternalConfig =
            toml_edit::de::from_str("[queue]\ntimebox = 0\n").unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn auto_advance_is_a_table() {
        assert_eq!(parse("").queue.auto_advance, None);
        let config = parse("[queue.auto_advance]\nshow_answer_after = 15\naction = \"again\"\n");
        assert_eq!(
            config.queue.auto_advance,
            Some(AutoAdvance {
                show_answer_after: Duration::seconds(15),
                rate_after: Duration::zero(),
                action: AutoAdvanceAction::Again,
            })
        );
        let mut config: SparesExternalConfig =
            toml_edit::de::from_str("[queue.auto_advance]\nrate_after = -1\n").unwrap();
        assert!(config.validate().is_err());
    }

    #[test]
    fn answer_time_is_capped() {
        let unset = SparesExternalConfig::default();
        assert_eq!(
            unset.cap_answer_time(Duration::seconds(-5), Duration::hours(2)),
            (Duration::seconds(-5), Duration::hours(2))
        );
        let config = SparesExternalConfig {
            maximum_answer_time: Some(Duration::seconds(60)),
            ..SparesExternalConfig::default()
        };
        let cap = |recall, rate| {
            let (recall, rate) =
                config.cap_answer_time(Duration::seconds(recall), Duration::seconds(rate));
            (recall.num_seconds(), rate.num_seconds())
        };
        assert_eq!(cap(5, 2), (5, 2));
        // The rating gets what the recall leaves of the 60 seconds.
        assert_eq!(cap(50, 30), (50, 10));
        assert_eq!(cap(600, 30), (60, 0));
        assert_eq!(cap(-5, 2), (0, 2));
        let mut config = SparesExternalConfig {
            maximum_answer_time: Some(Duration::zero()),
            ..SparesExternalConfig::default()
        };
        assert!(config.validate().is_err());
    }

    fn parse(toml: &str) -> SparesExternalConfig {
        let mut config: SparesExternalConfig = toml_edit::de::from_str(toml).unwrap();
        config.validate().unwrap();
        config
    }

    #[test]
    fn a_devices_config_has_this_machines_settings_but_not_how_to_reach_the_server() {
        let host = "audio_player = \"mpv\" # mine\nmaximum_interval = 100\n\n\
                    [sync]\nremote_host = \"me@vps\"\nurl = \"https://vps\"\n\
                    interval_minutes = 15\n\n\
                    [leech]\nlapses_threshold = 8\n";
        let device = server_config(host).unwrap();
        let config = parse(&device);
        assert_eq!(config.audio_player, "mpv");
        assert!(!config.render_browser_parsers);
        assert_eq!(config.sync.url, None);
        assert!(!device.contains("[sync]"), "{device}");
        assert!(device.contains("# mine"), "{device}");
        // The collection's settings come with the sync
        assert!(!device.contains("maximum_interval"), "{device}");
        assert!(!device.contains("leech"), "{device}");
        // An existing value is replaced.
        let device = server_config("render_browser_parsers = true\n").unwrap();
        assert!(!parse(&device).render_browser_parsers);
        assert_eq!(device.matches("render_browser_parsers").count(), 1);
    }

    #[test]
    fn set_sync_values_keeps_the_rest_of_the_file() {
        let values = || {
            [
                ("remote_host", "me@vps".into()),
                ("url", "https://vps".into()),
                ("interval_minutes", 15.into()),
            ]
        };
        let original = "maximum_interval = 8640000 # 100 days\n\n\
                        [sync] # how to reach the server\nurl = \"https://old\" # replaced\n\
                        push_delay_seconds = 45\n\n[leech]\nlapses_threshold = 8\n";
        let written = set_sync_values(original, values()).unwrap();
        let config = parse(&written);
        assert_eq!(config.sync.remote_host.as_deref(), Some("me@vps"));
        assert_eq!(config.sync.url.as_deref(), Some("https://vps"));
        assert_eq!(config.sync.interval_minutes, 15);
        assert_eq!(config.sync.push_delay_seconds, 45);
        assert_eq!(config.leech.lapses_threshold, 8);
        assert!(written.contains("# 100 days"), "{written}");
        assert!(written.contains("# how to reach the server"), "{written}");
        assert_eq!(written.matches("url =").count(), 1, "{written}");
        assert!(
            written.find("interval_minutes") < written.find("[leech]"),
            "{written}"
        );

        // Without a [sync] table, or a file
        let written = set_sync_values("[leech]\nlapses_threshold = 8\n", values()).unwrap();
        assert_eq!(parse(&written).sync.url.as_deref(), Some("https://vps"));
        assert_eq!(parse(&written).leech.lapses_threshold, 8);
        let written = set_sync_values("", values()).unwrap();
        assert_eq!(parse(&written).sync.interval_minutes, 15);
    }

    #[test]
    fn placement_defaults_to_enabled() {
        let config = parse("");
        assert!(config.load_balance);
        assert!(config.disperse_siblings);
    }

    #[test]
    fn learning_steps_are_validated() {
        let steps = parse("learning_steps = [30, 600, 3600]\nrelearning_steps = []\n");
        assert_eq!(steps.learning_steps[1], Duration::minutes(10));
        assert_eq!(steps.relearning_steps, Vec::<Duration>::new());
        for invalid in [
            "learning_steps = [0]",
            "learning_steps = [86400]",
            "learning_steps = [600, 60]",
            "relearning_steps = [600, 600]",
        ] {
            let mut config: SparesExternalConfig = toml_edit::de::from_str(invalid).unwrap();
            assert!(config.validate().is_err(), "{invalid} must be rejected");
        }
    }

    #[test]
    fn fsrs_parameters_are_validated() {
        assert_eq!(parse("").fsrs_parameters, Vec::<f32>::new());
        let defaults = fsrs_rs::FSRS6_DEFAULT_PARAMETERS
            .iter()
            .map(|parameter| parameter.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        assert_eq!(
            parse(&format!("fsrs_parameters = [{defaults}]"))
                .fsrs_parameters
                .len(),
            21
        );
        let fsrs7 = fsrs_rs::DEFAULT_PARAMETERS
            .iter()
            .map(|parameter| parameter.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let mut config = parse(&format!("fsrs_parameters = [{fsrs7}]"));
        assert_eq!(config.fsrs_parameters.len(), 34);
        assert!(config.validate().is_ok());
        for invalid in ["fsrs_parameters = [1.0, 2.0]", "fsrs_parameters = [nan]"] {
            let mut config: SparesExternalConfig = toml_edit::de::from_str(invalid).unwrap();
            assert!(config.validate().is_err(), "{invalid} must be rejected");
        }
    }

    #[test]
    fn setting_fsrs_parameters_keeps_the_rest_of_the_file() {
        let original = indoc::indoc! {r"
            # My settings
            load_balance = false # keep this

            [leech]
            lapses_threshold = 4
        "};
        let parameters = fsrs_rs::FSRS6_DEFAULT_PARAMETERS.to_vec();
        let written = fsrs_written(original, &parameters, None);
        assert!(written.contains("# My settings"), "{written}");
        assert!(written.contains("# keep this"), "{written}");
        let config = parse(&written);
        assert!(!config.load_balance);
        assert_eq!(config.leech.lapses_threshold, 4);
        assert_eq!(config.fsrs_parameters, parameters);

        // Setting them again replaces them rather than adding a second key.
        let rewritten = fsrs_written(&written, &parameters[..19], None);
        assert_eq!(parse(&rewritten).fsrs_parameters, parameters[..19]);
    }

    #[test]
    fn fitted_parameters_say_when_and_to_how_many_reviews() {
        let parameters = fsrs_rs::FSRS6_DEFAULT_PARAMETERS.to_vec();
        let fitted = FittedAt {
            date: NaiveDate::from_ymd_opt(2026, 11, 26).unwrap(),
            review_count: 16_682,
        };
        let written = fsrs_written("load_balance = false\n", &parameters, Some(fitted));
        let config = parse(&written);
        assert_eq!(config.fsrs_parameters_fitted_at, Some(fitted.date));
        assert_eq!(config.fsrs_parameters_review_count, Some(16_682));
        assert!(!config.load_balance);

        // Parameters not fitted here, as an undo back to hand-set ones writes, have neither
        let rewritten = fsrs_written(&written, &parameters, None);
        let config = parse(&rewritten);
        assert_eq!(config.fsrs_parameters_fitted_at, None);
        assert_eq!(config.fsrs_parameters_review_count, None);
    }

    #[test]
    fn leech_action_repeats_every_half_threshold() {
        let leech = LeechConfig::default();
        let acted_on = (1..=20)
            .filter(|&lapses| leech.acts_on(lapses))
            .collect::<Vec<_>>();
        assert_eq!(acted_on, [8, 12, 16, 20]);

        let every_lapse = LeechConfig {
            lapses_threshold: 1,
            ..LeechConfig::default()
        };
        assert!((1..=3).all(|lapses| every_lapse.acts_on(lapses)));

        let none = LeechConfig {
            action: LeechAction::None,
            ..LeechConfig::default()
        };
        assert!(!none.acts_on(8));
    }

    /// The example on [`LeechConfig`].
    #[test]
    fn documented_leech_example_parses() {
        let config = parse(indoc::indoc! {r#"
            [leech]
            lapses_threshold = 8
            action = "suspend"
            tag_name = "leech"
        "#});
        assert_eq!(config.leech.action, LeechAction::Suspend);
        assert_eq!(config.leech.tag_name, "leech");
    }

    /// The example on [`StatisticsConfig`].
    #[test]
    fn documented_statistics_example_parses() {
        let config = parse(indoc::indoc! {r"
            [statistics]
            mature_threshold_days = 7
        "});
        assert_eq!(config.statistics.mature_threshold_days, 7);
        assert_eq!(parse("").statistics.mature_threshold_days, 21);
    }

    /// The example on [`QueueConfig`].
    #[test]
    fn documented_queue_example_parses() {
        let config = parse(indoc::indoc! {r#"
            [queue]
            review_order = "retrievability"
            new_order = "random_note"
            new_review_mix = "interleaved"
            interleave_by = "top_level_tag"
            learn_ahead_limit = 1200
        "#});
        assert_eq!(config.queue.review_order, ReviewOrder::Retrievability);
        assert_eq!(config.queue.new_order, NewCardOrder::RandomNote);
        assert_eq!(config.queue.new_review_mix, NewReviewMix::Interleaved);
        assert_eq!(config.queue.interleave_by, InterleaveBy::TopLevelTag);
        assert_eq!(config.queue.learn_ahead_limit, Duration::minutes(20));
    }

    #[test]
    fn specific_easy_dates_are_added_keeping_the_rest() {
        let dates = [
            NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 26).unwrap(),
        ];
        let written = easy_written(
            indoc::indoc! {r#"
                # my settings
                load_balance = true

                [easy_days]
                # holidays
                specific_dates = ["2026-12-25"]

                [leech]
                lapses_threshold = 8
            "#},
            &dates,
        )
        .unwrap();
        assert!(written.contains("# my settings"), "{written}");
        assert!(written.contains("# holidays"), "{written}");
        let config = parse(&written);
        assert_eq!(config.easy_days.specific_dates, dates.into());
        assert_eq!(config.leech.lapses_threshold, 8);
        assert_eq!(written.matches("2026-12-25").count(), 1, "{written}");

        // Without an [easy_days] table
        let written = easy_written("load_balance = true\n", &dates).unwrap();
        assert_eq!(parse(&written).easy_days.specific_dates, dates.into());
    }

    /// A typical scheduling setup.
    #[test]
    fn documented_scheduling_example_parses() {
        let config = parse(indoc::indoc! {r#"
            learning_steps = [60, 600]  # 1 and 10 minutes
            relearning_steps = [600]    # 10 minutes
            load_balance = true
            disperse_siblings = true
            fsrs_parameters = [0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542]

            [easy_days]
            days_to_workload_percentage = { Mon = 1.0, Tue = 1.0, Wed = 1.0, Thu = 1.0, Fri = 1.0, Sat = 1.0, Sun = 0.5 }
            specific_dates = ["2026-12-25"]
        "#});
        assert_eq!(
            config.easy_days.specific_dates,
            [NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()].into()
        );
        assert_eq!(config.fsrs_parameters.len(), 21);
        let workload = &config.easy_days.days_to_workload_percentage;
        assert!((workload[&Weekday::Sun] * 2.0 - workload[&Weekday::Mon]).abs() < 1e-9);
    }

    #[test]
    fn preset_and_goal_queries_using_config_dependent_fields_do_not_recurse() {
        let toml = indoc::indoc! {r#"
            day_starts_at = 4
            time_zone = "UTC"

            [queue.presets.recent]
            query = "c.rated[today]=1 or c.postponed[today] or c.retrievability[today+7d]<0.8 or linked_to_note=(created_at>=today)"

            [goals.exam]
            date = "2027-05-01"
            query = "c.rated[>=today-7d] and c.retrievability[today+14d]<0.9 and linked_to_note=(updated_at>=today-30d)"
        "#};
        let config = parse_external_config(toml).unwrap();
        assert!(config.queue.presets["recent"].query_sql.is_some());
        assert_ne!(config.goals["exam"].query_sql, "");
    }

    #[test]
    fn unknown_keys_are_rejected_and_easy_days_stay_unmutated() {
        assert!(parse_external_config("not_a_real_setting = 1\n").is_err());
        assert!(parse_external_config("[queue]\nnot_a_real_key = 1\n").is_err());
        assert!(parse_external_config("[sync]\nintervl_minutes = 5\n").is_err());

        let config = parse_external_config(indoc::indoc! {r"
            fsrs_optimizer_ignore_reviews_before = 2026-01-31
            [easy_days]
            specific_dates = [2026-12-25]
        "})
        .unwrap();
        assert_eq!(
            config.fsrs_optimizer_ignore_reviews_before,
            NaiveDate::from_ymd_opt(2026, 1, 31)
        );
        assert_eq!(
            config.easy_days.days_to_workload_percentage[&Weekday::Mon],
            1.0
        );
        assert!((config.easy_days.normalized_share(Weekday::Mon) - 1.0 / 7.0).abs() < 1e-9);
    }

    #[test]
    fn strip_unknown_collection_keys_drops_future_settings_and_keeps_known_ones() {
        let toml = indoc::indoc! {r#"
            new_cards_daily_limit = 15
            future_top_level = true

            [queue]
            review_order = "retrievability"
            future_queue_option = 42

            [future_section]
            a = 1
            b = "two"
        "#};
        // Strict parsing still rejects it (for user edits / config.toml)
        assert!(parse_external_config(toml).is_err());
        // Forward-compatible stripping drops only the unknown keys/sections
        let cleaned = strip_unknown_collection_keys(toml).unwrap();
        let config = parse_external_config(&cleaned).unwrap();
        assert_eq!(config.new_cards_daily_limit, 15);
        assert_eq!(config.queue.review_order, ReviewOrder::Retrievability);
        // Real type/validation errors are not masked
        assert!(strip_unknown_collection_keys("new_cards_daily_limit = \"oops\"\n").is_none());
    }

    #[test]
    fn strip_unknown_handles_nested_preset_keys_array_of_tables_and_enum_variants() {
        let toml = indoc::indoc! {r#"
            new_cards_daily_limit = 20

            [queue]
            review_order = "future_order_mode"

            [queue.presets.math]
            query = "tag=math"
            fsrs_parameters = [0.4, 0.6]

            [goals.exam]
            query = "tag=math"
            date = "2027-06-01"
            milestones = [{ date = "2027-04-01", new_left = 50, future_milestone_flag = true }]
        "#};
        let cleaned = strip_unknown_collection_keys(toml).unwrap();
        let config = parse_external_config(&cleaned).unwrap();
        assert_eq!(config.new_cards_daily_limit, 20);
        assert_eq!(config.queue.review_order, ReviewOrder::default());
        assert!(config.queue.presets.contains_key("math"));
        assert!(config.goals.contains_key("exam"));
        assert_eq!(config.goals["exam"].milestones.len(), 1);
    }

    #[test]
    fn validate_preserving_existing_unknowns_allows_edits_but_rejects_new_typos() {
        let before = indoc::indoc! {r#"
            new_cards_daily_limit = 15

            [queue.presets.math]
            query = "tag=math"
            fsrs_parameters = [0.4, 0.6]
        "#};
        // Editing another setting while keeping the v1.1+ preset key succeeds.
        let after_ok = indoc::indoc! {r#"
            new_cards_daily_limit = 25

            [queue.presets.math]
            query = "tag=math"
            fsrs_parameters = [0.4, 0.6]
        "#};
        assert!(validate_preserving_existing_unknowns(before, after_ok, "settings").is_ok());

        // Introducing a brand-new unknown key is still rejected.
        let after_typo = indoc::indoc! {r#"
            new_cards_daily_limit = 25
            new_typo_key = true

            [queue.presets.math]
            query = "tag=math"
            fsrs_parameters = [0.4, 0.6]
        "#};
        assert!(validate_preserving_existing_unknowns(before, after_typo, "settings").is_err());
    }
}
