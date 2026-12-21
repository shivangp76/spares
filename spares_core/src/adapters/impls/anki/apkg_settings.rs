//! Anki's settings as spares' (see [`crate::config::SparesExternalConfig`]): the options of its
//! decks, and the preferences of its collection.
//!
//! ## Where they go
//!
//! - A deck became a tag, so its options become a `[queue.presets.<tag>]` for that tag: its daily
//!   limits, orders, steps and sibling burying. Subdecks with their parent's options are covered
//!   by the parent's preset, as a preset applies to child tags too. The others get a preset of
//!   their own, listed before their parent's, as the first that matches a card is used.
//! - What spares has once for the whole collection (the FSRS parameters, the longest interval,
//!   leeches, easy days...) comes from the options most cards use, or the Default deck's if it has
//!   cards. So do the settings of cards in no preset. The daily limit of new cards, which caps
//!   the presets', is the sum of the decks'.
//! - The day's start, the learn ahead limit and the like come from Anki's preferences.
//!
//! Only a whole collection (`.colpkg`, or a profile) changes settings of the whole collection: a
//! deck's package has no preferences, and is often someone else's, so it only adds presets, and
//! none for decks with Anki's default options.
//!
//! ## What is kept
//!
//! A setting the collection has already is never changed: [`SettingsReport::kept`] lists the ones
//! Anki has another value for. What Anki has and spares doesn't is in [`SettingsReport::notes`].

use std::collections::BTreeSet;
use std::collections::HashMap;

use chrono::NaiveDate;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use sqlx::SqlitePool;
use toml_edit::DocumentMut;

use super::apkg::ProtoValue;
use super::apkg::has_table;
use super::apkg::normalize_tag;
use super::apkg::proto_fields;
use crate::Error;
use crate::config::SparesExternalConfig;
use crate::settings;

const SECONDS_PER_DAY: i64 = 86_400;

/// A limit from which Anki's manual says it is no limit
const NO_LIMIT: u32 = 9999;

/// The options of an Anki deck (its "preset", `DeckConfig` in Anki), as far as spares has them.
/// Enums are Anki's numbers, the same in both of its formats.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is an independent option"
)]
pub(super) struct DeckOptions {
    pub(super) name: String,
    new_per_day: u32,
    reviews_per_day: u32,
    /// In minutes
    learn_steps: Vec<f64>,
    relearn_steps: Vec<f64>,
    fsrs_params: Vec<f32>,
    pub(super) desired_retention: Option<f64>,
    insert_random: bool,
    gather_priority: u64,
    sort_order: u64,
    review_order: u64,
    new_mix: u64,
    bury_new: bool,
    bury_reviews: bool,
    leech_suspend: bool,
    leech_threshold: u32,
    /// In days
    maximum_interval: u32,
    /// In seconds
    maximum_answer_time: u32,
    /// From Monday, 1 for a normal day
    easy_days: Vec<f64>,
    auto_advance: bool,
    ignore_reviews_before: String,
}

impl Default for DeckOptions {
    /// Anki's defaults
    fn default() -> Self {
        Self {
            name: String::new(),
            new_per_day: 20,
            reviews_per_day: 200,
            learn_steps: vec![1.0, 10.0],
            relearn_steps: vec![10.0],
            fsrs_params: Vec::new(),
            desired_retention: Some(0.9),
            insert_random: false,
            gather_priority: 0,
            sort_order: 0,
            review_order: 0,
            new_mix: 0,
            bury_new: false,
            bury_reviews: false,
            leech_suspend: false,
            leech_threshold: 8,
            maximum_interval: 36_500,
            maximum_answer_time: 60,
            easy_days: Vec::new(),
            auto_advance: false,
            ignore_reviews_before: String::new(),
        }
    }
}

/// A desired retention spares takes, to the hundredth of a percent, as Anki keeps it as an `f32`
pub(super) fn valid_retention(retention: f64) -> Option<f64> {
    let retention = (retention * 10_000.0).round() / 10_000.0;
    (0.7..=0.99).contains(&retention).then_some(retention)
}

/// An `f32` as the shortest decimal that reads back as it, so 0.1 isn't 0.10000000149011612
fn shortest(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

fn is_fsrs_params(params: &[f32]) -> bool {
    matches!(params.len(), 17 | 19 | 21) && params.iter().all(|p| p.is_finite())
}

impl DeckOptions {
    /// From Anki 2.1.28+'s `DeckConfig.Config` protobuf message. A number it lacks is 0.
    pub(super) fn from_proto(name: &str, config: &[u8]) -> Self {
        let fields = proto_fields(config);
        let last = |number: u64| {
            fields
                .iter()
                .rev()
                .find_map(|(n, value)| (*n == number).then_some(*value))
        };
        let varint = |number: u64| match last(number) {
            Some(ProtoValue::Varint(v)) => v,
            _ => 0,
        };
        let int = |number: u64| u32::try_from(varint(number)).unwrap_or(u32::MAX);
        let float = |number: u64| match last(number) {
            Some(ProtoValue::Fixed32(bytes)) => shortest(f32::from_le_bytes(bytes)),
            _ => 0.0,
        };
        // Packed, as proto3 writes them
        let floats = |number: u64| -> Vec<f32> {
            match last(number) {
                Some(ProtoValue::Bytes(bytes)) => bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect(),
                _ => Vec::new(),
            }
        };
        let decimals = |number: u64| floats(number).into_iter().map(shortest).collect();
        Self {
            name: name.to_string(),
            new_per_day: int(9),
            reviews_per_day: int(10),
            learn_steps: decimals(1),
            relearn_steps: decimals(2),
            fsrs_params: [6, 5, 3]
                .into_iter()
                .map(floats)
                .find(|params| is_fsrs_params(params))
                .unwrap_or_default(),
            desired_retention: valid_retention(float(37)),
            insert_random: varint(20) == 1,
            gather_priority: varint(34),
            sort_order: varint(32),
            review_order: varint(33),
            new_mix: varint(30),
            bury_new: varint(27) != 0,
            bury_reviews: varint(28) != 0,
            leech_suspend: varint(21) == 0,
            leech_threshold: int(22),
            maximum_interval: int(16),
            maximum_answer_time: int(24),
            easy_days: decimals(4),
            auto_advance: float(41) > 0.0 || float(42) > 0.0,
            ignore_reviews_before: match last(46) {
                Some(ProtoValue::Bytes(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                _ => String::new(),
            },
        }
    }

    /// From the JSON of older versions (`col.dconf`). What they lack has Anki's default.
    pub(super) fn from_json(config: &Value) -> Self {
        let default = Self::default();
        let at = |path: &str| config.pointer(path);
        let number = |path: &str| at(path).and_then(Value::as_f64);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "`as` keeps it in range"
        )]
        let int = |path: &str, default: u32| number(path).map_or(default, |n| n as u32);
        let floats = |path: &str| -> Option<Vec<f64>> {
            Some(
                at(path)?
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_f64)
                    .collect(),
            )
        };
        let bool_at = |path: &str| at(path).and_then(Value::as_bool).unwrap_or(false);
        #[expect(clippy::cast_possible_truncation, reason = "Anki has them as `f32`")]
        let params = |path: &str| -> Vec<f32> {
            let values = floats(path).unwrap_or_default();
            values.into_iter().map(|p| p as f32).collect()
        };
        Self {
            name: at("/name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            new_per_day: int("/new/perDay", default.new_per_day),
            reviews_per_day: int("/rev/perDay", default.reviews_per_day),
            learn_steps: floats("/new/delays").unwrap_or(default.learn_steps),
            relearn_steps: floats("/lapse/delays").unwrap_or(default.relearn_steps),
            fsrs_params: ["/fsrsParams6", "/fsrsParams5", "/fsrsWeights"]
                .into_iter()
                .map(params)
                .find(|params| is_fsrs_params(params))
                .unwrap_or_default(),
            desired_retention: number("/desiredRetention").and_then(valid_retention),
            // 0 is random here, and 1 in order
            insert_random: int("/new/order", 1) == 0,
            gather_priority: int("/newGatherPriority", 0).into(),
            sort_order: int("/newSortOrder", 0).into(),
            review_order: int("/reviewOrder", 0).into(),
            new_mix: int("/newMix", 0).into(),
            bury_new: bool_at("/new/bury"),
            bury_reviews: bool_at("/rev/bury"),
            leech_suspend: int("/lapse/leechAction", 1) == 0,
            leech_threshold: int("/lapse/leechFails", default.leech_threshold),
            maximum_interval: int("/rev/maxIvl", default.maximum_interval),
            maximum_answer_time: int("/maxTaken", default.maximum_answer_time),
            easy_days: floats("/easyDaysPercentages").unwrap_or_default(),
            auto_advance: ["/secondsToShowQuestion", "/secondsToShowAnswer"]
                .into_iter()
                .any(|path| number(path).unwrap_or(0.0) > 0.0),
            ignore_reviews_before: at("/ignoreRevlogsBeforeDate")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }
    }

    /// What spares sets once for all cards rather than by preset, that `self` has another value
    /// for than `main`, whose are carried over
    fn set_once_differently(&self, main: &Self) -> Vec<&'static str> {
        let normal = vec![1.0; 7];
        let week = |options: &Self| match options.easy_days.len() {
            7 => options.easy_days.clone(),
            _ => normal.clone(),
        };
        [
            (
                "maximum interval",
                self.maximum_interval != main.maximum_interval,
            ),
            (
                "maximum answer seconds",
                self.maximum_answer_time != main.maximum_answer_time,
            ),
            (
                "leeches",
                (self.leech_threshold, self.leech_suspend)
                    != (main.leech_threshold, main.leech_suspend),
            ),
            ("easy days", week(self) != week(main)),
            ("new/review order", self.new_mix != main.new_mix),
            (
                "\"ignore cards reviewed before\"",
                self.ignore_reviews_before != main.ignore_reviews_before,
            ),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }

    /// Whether what a preset takes of these is as in Anki's defaults
    fn is_default(&self) -> bool {
        let default = Self::default();
        let of_preset = |options: &Self| {
            (
                options.new_per_day,
                options.reviews_per_day,
                steps(&options.learn_steps),
                steps(&options.relearn_steps),
                options.new_order(),
                options.review_order(),
                (options.bury_new, options.bury_reviews),
            )
        };
        of_preset(self) == of_preset(&default)
    }

    fn new_order(&self) -> &'static str {
        match (self.gather_priority, self.sort_order) {
            (4, _) | (_, 4) => "random",
            (3 | 5, _) | (_, 3) => "random_note",
            (2, _) => "newest_first",
            _ if self.insert_random => "random_note",
            _ => "created",
        }
    }

    /// The review order, or Anki's name of one spares doesn't have
    fn review_order(&self) -> Result<&'static str, &'static str> {
        match self.review_order {
            3 => Err("ascending intervals"),
            4 => Err("descending intervals"),
            // An SM-2 ease is the opposite of FSRS's difficulty
            5 => Ok("difficulty_descending"),
            6 => Ok("difficulty_ascending"),
            7 => Ok("retrievability"),
            8 => Ok("random"),
            9 => Ok("position"),
            10 => Err("latest added first"),
            11 => Err("descending retrievability"),
            12 => Ok("relative_overdueness"),
            _ => Ok("due"),
        }
    }
}

/// Steps in minutes as spares takes them: in seconds, each under a day and longer than the one
/// before. Also returns whether some were left out.
fn steps(minutes: &[f64]) -> (Vec<i64>, bool) {
    let mut seconds: Vec<i64> = Vec::new();
    for step in minutes {
        #[expect(clippy::cast_possible_truncation, reason = "`as` keeps it in range")]
        let step = (step * 60.0).round() as i64;
        if step > 0 && step < SECONDS_PER_DAY && seconds.last().is_none_or(|last| step > *last) {
            seconds.push(step);
        }
    }
    let dropped = seconds.len() < minutes.len();
    (seconds, dropped)
}

/// The preferences of an Anki collection
#[derive(Clone, Debug, Default)]
pub(super) struct Preferences {
    values: HashMap<String, Value>,
}

impl Preferences {
    fn int(&self, key: &str) -> Option<i64> {
        self.values.get(key).and_then(Value::as_i64)
    }

    fn bool(&self, key: &str) -> Option<bool> {
        self.values.get(key).and_then(Value::as_bool)
    }
}

/// A deck, as its options are read
#[derive(Clone, Debug, Default)]
pub(super) struct DeckNode {
    /// `Parent::Child`
    pub(super) name: String,
    pub(super) is_filtered: bool,
    /// Its [`DeckOptions`]' id
    pub(super) options_id: i64,
    /// Its own limits, in place of its options'
    pub(super) new_limit: Option<u32>,
    pub(super) review_limit: Option<u32>,
    pub(super) desired_retention: Option<f64>,
}

/// Anki's settings
#[derive(Clone, Debug, Default)]
pub(super) struct AnkiSettings {
    pub(super) options: HashMap<i64, DeckOptions>,
    pub(super) preferences: Preferences,
}

pub(super) async fn load(pool: &SqlitePool) -> Result<AnkiSettings, Error> {
    let sqlx_error = |e| Error::Sqlx { source: e };
    let mut options = HashMap::new();
    if has_table(pool, "deck_config").await? {
        let rows: Vec<(i64, String, Vec<u8>)> =
            sqlx::query_as("SELECT id, name, config FROM deck_config")
                .fetch_all(pool)
                .await
                .map_err(sqlx_error)?;
        for (id, name, config) in rows {
            options.insert(id, DeckOptions::from_proto(&name, &config));
        }
    } else {
        let raw: String = sqlx::query_scalar("SELECT dconf FROM col")
            .fetch_one(pool)
            .await
            .map_err(sqlx_error)?;
        let parsed: Map<String, Value> = serde_json::from_str(&raw).unwrap_or_default();
        for (id, config) in parsed {
            if let Ok(id) = id.parse() {
                options.insert(id, DeckOptions::from_json(&config));
            }
        }
    }
    let values = if has_table(pool, "config").await? {
        let rows: Vec<(String, Vec<u8>)> = sqlx::query_as("SELECT KEY, val FROM config")
            .fetch_all(pool)
            .await
            .map_err(sqlx_error)?;
        rows.into_iter()
            .filter_map(|(key, value)| Some((key, serde_json::from_slice(&value).ok()?)))
            .collect()
    } else {
        let raw: String = sqlx::query_scalar("SELECT conf FROM col")
            .fetch_one(pool)
            .await
            .map_err(sqlx_error)?;
        serde_json::from_str(&raw).unwrap_or_default()
    };
    Ok(AnkiSettings {
        options,
        preferences: Preferences { values },
    })
}

/// What carrying Anki's settings over did, or would do
#[derive(Clone, Debug, Default)]
pub(super) struct SettingsReport {
    /// The settings set, as `key = value`
    pub(super) set: Vec<String>,
    /// The settings the collection had already, which Anki has another value for
    pub(super) kept: Vec<String>,
    /// What spares has no setting for
    pub(super) notes: Vec<String>,
}

/// The settings text being changed, and what is said about it
struct Writer<'a> {
    doc: &'a mut DocumentMut,
    /// The collection's settings before, as JSON
    before: Value,
    defaults: Value,
    report: SettingsReport,
}

impl Writer<'_> {
    /// The value in effect at `path`: the collection's, or the default
    fn current(&self, path: &[&str]) -> &Value {
        let at = |root| path.iter().try_fold(root, |v: &Value, key| v.get(key));
        at(&self.before)
            .or_else(|| at(&self.defaults))
            .unwrap_or(&Value::Null)
    }

    fn write(&mut self, path: &[&str], value: &Value) -> Result<(), Error> {
        let toml = settings::json_to_toml(value).and_then(|toml| settings::parse_value(&toml));
        let item = toml.map_err(|e| super::apkg::adapter_error(format!("{path:?}: {e}")))?;
        let path: Vec<String> = path.iter().map(ToString::to_string).collect();
        settings::set_item(self.doc, &path, Some(item));
        Ok(())
    }

    /// Sets the setting at `path`, unless the collection sets it already or `value` is its
    /// default. Returns the value then in effect.
    fn set(&mut self, path: &[&str], value: Value) -> Result<Value, Error> {
        let in_collection = path
            .iter()
            .try_fold(&self.before, |v, key| v.get(key))
            .filter(|v| !v.as_array().is_some_and(Vec::is_empty));
        if let Some(current) = in_collection {
            let current = current.clone();
            if !same(&current, &value) {
                self.report.kept.push(format!(
                    "{} = {} (Anki has {})",
                    path.join("."),
                    shown(&current),
                    shown(&value)
                ));
            }
            return Ok(current);
        }
        if !same(self.current(path), &value) {
            self.write(path, &value)?;
        }
        Ok(value)
    }
}

/// Whether two values are the same, `1` and `1.0` included
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        _ => a == b,
    }
}

/// A value for a report: a long list (the FSRS parameters) by its length
fn shown(value: &Value) -> String {
    match value {
        Value::Array(values) if values.len() > 8 => format!("[{} numbers]", values.len()),
        _ => value.to_string(),
    }
}

/// A deck whose cards, and those of its subdecks with the same options, get one preset
struct Root<'a> {
    name: &'a str,
    options: &'a DeckOptions,
    new_limit: u32,
    review_limit: u32,
}

/// Whether a deck's cards get no tag of it (see `convert_note`)
pub(super) fn is_untagged(deck_name: &str) -> bool {
    deck_name.eq_ignore_ascii_case("default") || deck_name.eq_ignore_ascii_case("spares")
}

/// The decks to make presets of: for each deck with cards, the furthest parent whose options hold
/// for it. Subdecks before their parents.
fn roots<'a>(
    source: &'a AnkiSettings,
    decks: &'a HashMap<i64, DeckNode>,
    cards: &HashMap<i64, usize>,
    defaults: &'a DeckOptions,
) -> Vec<Root<'a>> {
    let by_name: HashMap<&str, &DeckNode> = decks
        .values()
        .filter(|deck| !deck.is_filtered)
        .map(|deck| (deck.name.as_str(), deck))
        .collect();
    let mut names = BTreeSet::new();
    for (id, deck) in decks {
        if deck.is_filtered || is_untagged(&deck.name) || cards.get(id).is_none_or(|n| *n == 0) {
            continue;
        }
        let mut deck = deck;
        // Its own limits are its own
        while deck.new_limit.is_none()
            && deck.review_limit.is_none()
            && let Some((parent, _)) = deck.name.rsplit_once("::")
            && let Some(parent) = by_name.get(parent)
            && parent.options_id == deck.options_id
        {
            deck = parent;
        }
        names.insert(deck.name.as_str());
    }
    let mut roots: Vec<Root<'_>> = names
        .into_iter()
        .map(|name| {
            let deck = by_name[name];
            let options = source.options.get(&deck.options_id).unwrap_or(defaults);
            Root {
                name,
                options,
                new_limit: deck.new_limit.unwrap_or(options.new_per_day),
                review_limit: deck.review_limit.unwrap_or(options.reviews_per_day),
            }
        })
        .collect();
    roots.sort_by_key(|root| std::cmp::Reverse(root.name.matches("::").count()));
    roots
}

/// Writes Anki's settings into `doc`, the collection's settings text. `cards` is how many of the
/// package's cards each deck has, by their home decks. `whole_collection` is whether the package
/// is a whole Anki collection (see the [module docs](self)).
#[expect(clippy::too_many_lines, reason = "a list of settings")]
pub(super) fn carry_over(
    doc: &mut DocumentMut,
    source: &AnkiSettings,
    decks: &HashMap<i64, DeckNode>,
    cards: &HashMap<i64, usize>,
    whole_collection: bool,
) -> Result<SettingsReport, Error> {
    let text = doc.to_string();
    let to_json = |config: &SparesExternalConfig| {
        serde_json::to_value(config).map_err(|e| super::apkg::adapter_error(e.to_string()))
    };
    let mut writer = Writer {
        before: toml_edit::de::from_str(&text)
            .map_err(|e| super::apkg::adapter_error(e.to_string()))?,
        defaults: to_json(&SparesExternalConfig::default())?,
        doc,
        report: SettingsReport::default(),
    };
    let default_options = DeckOptions::default();
    let mut roots = roots(source, decks, cards, &default_options);
    let normal_cards = |id: &i64, deck: &DeckNode| {
        let count = cards.get(id).copied().unwrap_or(0);
        if deck.is_filtered { 0 } else { count }
    };

    // Cards of each deck options
    let mut usage: HashMap<i64, usize> = HashMap::new();
    let mut untagged: Option<&DeckNode> = None;
    for (id, deck) in decks {
        let count = normal_cards(id, deck);
        *usage.entry(deck.options_id).or_default() += count;
        if count > 0 && is_untagged(&deck.name) {
            untagged = Some(deck);
        }
    }
    let mut used: Vec<(usize, i64, &DeckOptions)> = usage
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .filter_map(|(id, count)| Some((count, id, source.options.get(&id)?)))
        .collect();
    used.sort_by_key(|(count, id, _)| (std::cmp::Reverse(*count), *id));

    let mut dropped_steps = BTreeSet::new();
    let mut missing_orders = BTreeSet::new();
    let mut top_steps = |writer: &mut Writer<'_>, key: &str, minutes: &[f64], name: &str| {
        let (steps, dropped) = steps(minutes);
        if dropped {
            dropped_steps.insert(name.to_string());
        }
        writer.set(&[key], json!(steps))
    };

    if whole_collection && let Some(&(_, _, most_used)) = used.first() {
        // The options of cards in no preset, and of what is set once
        let main = untagged
            .and_then(|deck| source.options.get(&deck.options_id))
            .unwrap_or(most_used);
        // One deck needs no preset: its limits are the collection's
        let only = (untagged.is_none() && roots.len() == 1).then(|| roots.remove(0));
        let untagged_limits = untagged.map(|deck| {
            (
                deck.new_limit.unwrap_or(main.new_per_day),
                deck.review_limit.unwrap_or(main.reviews_per_day),
            )
        });
        let new_limit = only
            .iter()
            .chain(&roots)
            .map(|root| root.new_limit)
            .chain(untagged_limits.map(|(new, _)| new))
            .fold(0u32, u32::saturating_add);
        writer.set(&["new_cards_daily_limit"], json!(new_limit))?;
        // The reviews of several decks are held back by their presets
        let review_limit = match (&only, untagged_limits) {
            (Some(root), _) => Some(root.review_limit),
            (None, Some((_, reviews))) if roots.is_empty() => Some(reviews),
            _ => None,
        };
        if let Some(limit) = review_limit.filter(|limit| *limit < NO_LIMIT) {
            writer.set(&["reviews_daily_limit"], json!(limit))?;
        }

        let preferences = &source.preferences;
        // Anki's default is 4 too
        let hour = preferences.int("rollover").unwrap_or(4);
        if (0..24).contains(&hour) {
            writer.set(&["day_starts_at"], json!(hour))?;
        }
        if let Some(seconds) = preferences.int("collapseTime").filter(|s| *s >= 0) {
            writer.set(&["queue", "learn_ahead_limit"], json!(seconds))?;
        }
        if let Some(seconds) = preferences.int("timeLim").filter(|s| *s > 0) {
            writer.set(&["queue", "timebox"], json!(seconds))?;
        }
        if let Some(ignore) = preferences.bool("newCardsIgnoreReviewLimit") {
            writer.set(&["new_cards_ignore_review_limit"], json!(ignore))?;
        }
        if let Some(balance) = preferences.bool("loadBalancerEnabled") {
            writer.set(&["load_balance"], json!(balance))?;
        }

        top_steps(&mut writer, "learning_steps", &main.learn_steps, &main.name)?;
        top_steps(
            &mut writer,
            "relearning_steps",
            &main.relearn_steps,
            &main.name,
        )?;
        writer.set(&["queue", "new_order"], json!(main.new_order()))?;
        match main.review_order() {
            Ok(order) => {
                writer.set(&["queue", "review_order"], json!(order))?;
            }
            Err(order) => {
                missing_orders.insert(order);
            }
        }
        let mix = match main.new_mix {
            1 => "reviews_first",
            2 => "new_first",
            _ => "interleaved",
        };
        writer.set(&["queue", "new_review_mix"], json!(mix))?;
        writer.set(&["queue", "bury_new_siblings"], json!(main.bury_new))?;
        writer.set(&["queue", "bury_review_siblings"], json!(main.bury_reviews))?;
        if main.maximum_interval > 0 {
            // Not under the shortest interval, which is an error
            let minimum = writer.current(&["minimum_interval"]).as_i64().unwrap_or(0);
            let seconds = i64::from(main.maximum_interval) * SECONDS_PER_DAY;
            writer.set(&["maximum_interval"], json!(seconds.max(minimum)))?;
        }
        if main.maximum_answer_time > 0 {
            writer.set(&["maximum_answer_time"], json!(main.maximum_answer_time))?;
        }
        if main.leech_threshold > 0 {
            writer.set(&["leech", "lapses_threshold"], json!(main.leech_threshold))?;
        }
        let leech_action = if main.leech_suspend { "suspend" } else { "tag" };
        writer.set(&["leech", "action"], json!(leech_action))?;
        if main.easy_days.len() == 7 && main.easy_days.iter().any(|p| *p > 0.0) {
            let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
            for (day, percentage) in days.iter().zip(&main.easy_days) {
                writer.set(
                    &["easy_days", "days_to_workload_percentage", day],
                    json!(percentage.clamp(0.0, 1.0)),
                )?;
            }
        }
        if let Ok(date) = NaiveDate::parse_from_str(&main.ignore_reviews_before, "%Y-%m-%d")
            && date > NaiveDate::default()
        {
            writer.set(
                &["fsrs_optimizer_ignore_reviews_before"],
                json!(date.to_string()),
            )?;
        }

        for (_, _, options) in &used {
            let differs = options.set_once_differently(main);
            if !differs.is_empty() {
                writer.report.notes.push(format!(
                    "Spares has one setting for all cards for these, taken from the deck options \
                     `{}`, and `{}` has others: {}",
                    main.name,
                    options.name,
                    differs.join(", ")
                ));
            }
        }

        // Anki has parameters for each options, spares one set: the ones most cards use
        if preferences.bool("fsrs") == Some(true) {
            let fitted: Vec<&(usize, i64, &DeckOptions)> = used
                .iter()
                .filter(|(_, _, options)| !options.fsrs_params.is_empty())
                .collect();
            if let Some((_, _, options)) = fitted.first() {
                let params: Vec<f64> = options.fsrs_params.iter().map(|p| shortest(*p)).collect();
                writer.set(&["fsrs_parameters"], json!(params))?;
                if fitted.len() > 1 {
                    writer.report.notes.push(format!(
                        "Anki has FSRS parameters for {} deck options, and spares one set for all \
                         cards: those of `{}`, which most cards use. `spares card optimize \
                         --apply` fits them to all of your reviews",
                        fitted.len(),
                        options.name
                    ));
                }
            }
        }
        if used.iter().any(|(_, _, options)| options.auto_advance) {
            writer.report.notes.push(
                "Auto advance isn't carried over, as spares starts it with every review: set \
                 `queue.auto_advance` to use it"
                    .to_string(),
            );
        }
        let filtered = decks.values().filter(|deck| deck.is_filtered).count();
        if filtered > 0 {
            writer.report.notes.push(format!(
                "{filtered} filtered deck(s) aren't carried over: their cards are with those of \
                 their home decks"
            ));
        }
    } else if !whole_collection {
        roots.retain(|root| {
            !root.options.is_default()
                || root.new_limit != root.options.new_per_day
                || root.review_limit != root.options.reviews_per_day
        });
    }

    // The settings presets are compared with: a preset has what differs from them
    let after: Value = toml_edit::de::from_str(&writer.doc.to_string())
        .map_err(|e| super::apkg::adapter_error(e.to_string()))?;
    let top = |path: &[&str]| -> Value {
        let at = |root| path.iter().try_fold(root, |v: &Value, key| v.get(key));
        at(&after)
            .or_else(|| at(&writer.defaults))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let top_level = [
        ("learning_steps", top(&["learning_steps"])),
        ("relearning_steps", top(&["relearning_steps"])),
        ("new_order", top(&["queue", "new_order"])),
        ("review_order", top(&["queue", "review_order"])),
        ("bury_new_siblings", top(&["queue", "bury_new_siblings"])),
        (
            "bury_review_siblings",
            top(&["queue", "bury_review_siblings"]),
        ),
    ];
    let top_new_limit = top(&["new_cards_daily_limit"]).as_u64().unwrap_or(0);
    let mut capped = false;
    for root in &roots {
        let Some(tag) = normalize_tag(root.name) else {
            continue;
        };
        if writer
            .current(&["queue", "presets"])
            .as_object()
            .is_some_and(|presets| presets.contains_key(&tag))
        {
            writer.report.kept.push(format!("queue.presets.{tag}"));
            continue;
        }
        let options = root.options;
        let mut preset: Vec<(&str, Value)> = vec![
            ("tags", json!([tag])),
            ("new_cards_daily_limit", json!(root.new_limit)),
        ];
        capped |= u64::from(root.new_limit) > top_new_limit;
        if root.review_limit < NO_LIMIT {
            preset.push(("reviews_daily_limit", json!(root.review_limit)));
        }
        let (learning, dropped) = steps(&options.learn_steps);
        let (relearning, dropped_too) = steps(&options.relearn_steps);
        if dropped || dropped_too {
            dropped_steps.insert(options.name.clone());
        }
        let review_order = options.review_order();
        if let Err(order) = review_order {
            missing_orders.insert(order);
        }
        let values = [
            Some(json!(learning)),
            Some(json!(relearning)),
            Some(json!(options.new_order())),
            review_order.ok().map(|order| json!(order)),
            Some(json!(options.bury_new)),
            Some(json!(options.bury_reviews)),
        ];
        for ((key, top), value) in top_level.iter().zip(values) {
            if let Some(value) = value.filter(|value| !same(value, top)) {
                preset.push((key, value));
            }
        }
        for (key, value) in preset {
            writer.write(&["queue", "presets", &tag, key], &value)?;
        }
    }
    if capped {
        writer.report.notes.push(format!(
            "The collection's `new_cards_daily_limit` of {top_new_limit} still holds for all \
             decks together, and is under some decks' own"
        ));
    }
    if !dropped_steps.is_empty() {
        writer.report.notes.push(format!(
            "Steps of a day or longer, or no longer than the step before, are left out (FSRS \
             chooses such intervals) in the deck options {}",
            quoted(&dropped_steps)
        ));
    }
    if !missing_orders.is_empty() {
        writer.report.notes.push(format!(
            "Spares has no review order by {}: those cards come in the collection's \
             `queue.review_order`",
            missing_orders.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    let Writer {
        doc, mut report, ..
    } = writer;
    let doc_json: Value = toml_edit::de::from_str(&doc.to_string())
        .map_err(|e| super::apkg::adapter_error(e.to_string()))?;
    let before = settings::parse_document(&text, "the collection's settings")?;
    let set: Vec<Vec<String>> = settings::value_paths(doc)
        .into_iter()
        .filter(|path| settings::item_at(&before, path).is_none())
        .collect();
    report.set = set
        .iter()
        .map(|path| {
            let value = path.iter().try_fold(&doc_json, |v, key| v.get(key));
            format!(
                "{} = {}",
                path.join("."),
                value.map_or_else(String::new, shown)
            )
        })
        .collect();
    Ok(report)
}

fn quoted(names: &BTreeSet<String>) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
