//! Importing Anki packages (`.apkg`), end to end: the packages Anki itself made in
//! `tests/fixtures/anki` (see `make_fixtures.py` there for what each note is for), and packages
//! built here for what Anki can't be made to write.

use std::io::Cursor;
use std::io::Write as _;

use chrono::Utc;
use serde_json::Value;
use serde_json::json;
use sqlx::SqlitePool;

use super::apkg::ImportApkgOptions;
use super::apkg::ImportApkgResponse;
use super::apkg::import_apkg;

/// Anki 23.10+'s default export: `collection.anki21b`, zstd-compressed, protobuf media index
const EVERYTHING: &[u8] = include_bytes!("../../../../tests/fixtures/anki/everything.apkg");
/// "Support older Anki versions": `collection.anki21`, JSON media index
const EVERYTHING_LEGACY: &[u8] =
    include_bytes!("../../../../tests/fixtures/anki/everything_legacy.apkg");
/// The default export without scheduling, as a shared deck is
const EVERYTHING_NO_SCHEDULING: &[u8] =
    include_bytes!("../../../../tests/fixtures/anki/everything_no_scheduling.apkg");

const SCHEDULED: [(&str, &[u8]); 2] = [("default", EVERYTHING), ("legacy", EVERYTHING_LEGACY)];
const ALL: [(&str, &[u8]); 3] = [
    ("default", EVERYTHING),
    ("legacy", EVERYTHING_LEGACY),
    ("no scheduling", EVERYTHING_NO_SCHEDULING),
];

/// A fresh collection
async fn collection() -> SqlitePool {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    crate::collection::migrate(&pool).await.unwrap();
    pool
}

async fn import(bytes: &[u8], options: &ImportApkgOptions) -> (SqlitePool, ImportApkgResponse) {
    let pool = collection().await;
    let response = import_apkg(&pool, bytes, options, Utc::now())
        .await
        .unwrap();
    (pool, response)
}

#[derive(Debug)]
struct Imported {
    data: String,
    tags: Vec<String>,
    custom_data: Value,
    cards: Vec<ImportedCard>,
}

#[derive(Debug, sqlx::FromRow)]
struct ImportedCard {
    order: i64,
    state: i64,
    special_state: Option<i64>,
    flag: i64,
    desired_retention: f64,
    reviews: i64,
}

/// The collection's notes, in the order they were created, with their tags and cards
async fn notes(pool: &SqlitePool) -> Vec<Imported> {
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT n.id, n.data, n.custom_data,
                COALESCE((SELECT json_group_array(t.name) FROM note_tag nt JOIN tag t ON t.id = nt.tag_id
                          WHERE nt.note_id = n.id), '[]')
         FROM note n ORDER BY n.created_at, n.id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut notes = Vec::new();
    for (id, data, custom_data, tags) in rows {
        let cards: Vec<ImportedCard> = sqlx::query_as(
            r#"SELECT c."order", c.state, c.special_state, c.flag, c.desired_retention,
                      (SELECT COUNT(*) FROM review_log rl WHERE rl.card_id = c.id AND rl.kind = 0) AS reviews
               FROM card c WHERE c.note_id = ? ORDER BY c."order""#,
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .unwrap();
        let mut tags: Vec<String> = serde_json::from_str(&tags).unwrap();
        tags.sort();
        notes.push(Imported {
            data,
            tags,
            custom_data: serde_json::from_str(&custom_data).unwrap(),
            cards,
        });
    }
    notes
}

/// The note whose text has `needle`
fn find<'a>(notes: &'a [Imported], needle: &str) -> &'a Imported {
    let found: Vec<&Imported> = notes.iter().filter(|n| n.data.contains(needle)).collect();
    assert_eq!(found.len(), 1, "one note with {needle:?} in {notes:#?}");
    found[0]
}

#[sqlx::test]
async fn every_stock_note_type_imports_from_every_format(_pool: SqlitePool) {
    for (format, bytes) in ALL {
        let (pool, response) = import(bytes, &ImportApkgOptions::default()).await;
        assert_eq!(response.note_count, 11, "{format}: {response:?}");
        assert_eq!(response.skipped_notes, 0, "{format}: {response:?}");
        // The cloze note's fourth card, whose due date was set by hand before any review
        let expected = usize::from(bytes != EVERYTHING_NO_SCHEDULING);
        assert_eq!(response.warnings.len(), expected, "{format}: {response:?}");
        assert!(
            response
                .warnings
                .iter()
                .all(|w| w.starts_with("1 card(s) have a due date")),
            "{format}: {response:?}"
        );
        // A deck's package with Anki's default options has no settings to bring
        assert!(response.settings_set.is_empty(), "{format}: {response:?}");
        assert_eq!(response.media_count, 4, "{format}: {response:?}");
        assert_eq!(response.parsers_added, ["markdown"], "{format}");
        let notes = notes(&pool).await;
        assert_eq!(notes.len(), response.note_count, "{format}");

        // Basic: the back is a cloze
        let basic = find(&notes, "Mitochondria");
        assert!(
            basic.data.ends_with("{{[o:1] Mitochondria }}"),
            "{format}: {}",
            basic.data
        );
        assert_eq!(basic.cards.len(), 1, "{format}");
        // Basic (and reversed card): the reverse asks the front
        let reversed = find(&notes, "bonjour");
        assert!(
            reversed
                .data
                .starts_with("{{[o:1] bonjour }}\n\n{{[o:2] hello "),
            "{format}: {}",
            reversed.data
        );
        assert_eq!(
            reversed.cards.iter().map(|c| c.order).collect::<Vec<_>>(),
            [1, 2],
            "{format}"
        );
        // Basic (optional reversed card): a reverse only if "Add Reverse" isn't empty, whose
        // text isn't part of the note
        let with_reverse = find(&notes, "chat");
        assert_eq!(
            with_reverse.data, "{{[o:1] chat }}\n\n{{[o:2] cat }}",
            "{format}"
        );
        let without_reverse = find(&notes, "chien");
        assert_eq!(without_reverse.data, "chien\n\n{{[o:1] dog }}", "{format}");
        // Basic (type in the answer)
        let typed = find(&notes, "2 + 2");
        assert!(
            typed.data.contains("{{[o:1;t] 4 }}"),
            "{format}: {}",
            typed.data
        );
        // A custom note type: its first field is the front, the others the back
        let custom = find(&notes, "serendipity");
        assert_eq!(
            custom.data,
            "serendipity\n\n{{[o:1] a happy accident\n\nFinding it was serendipity. }}",
            "{format}"
        );
        // Media are stored under their hashed names, as portable paths
        assert!(
            basic.data.contains("![](spares-media/images/cell-"),
            "{format}: {}",
            basic.data
        );
        assert!(
            reversed
                .data
                .contains("[hello.mp3](spares-media/audio/hello-"),
            "{format}: {}",
            reversed.data
        );
        // Each note keeps where it came from
        // Each note keeps where it came from, but isn't linked to an Anki the `anki` branch
        // follows (`anki-note-id`)
        for note in &notes {
            assert!(
                note.custom_data.get("anki-apkg-note-id").is_some()
                    && note.custom_data.get("anki-guid").is_some()
                    && note.custom_data.get("anki-note-id").is_none(),
                "{format}: {note:?}"
            );
        }
    }
}

#[sqlx::test]
async fn importing_a_package_again_leaves_out_the_notes_it_imported(_pool: SqlitePool) {
    let pool = collection().await;
    let options = ImportApkgOptions::default();
    let first = import_apkg(&pool, EVERYTHING, &options, Utc::now())
        .await
        .unwrap();
    assert_eq!((first.note_count, first.duplicate_notes), (11, 0));
    // The same notes, from another export of the same collection
    let again = import_apkg(&pool, EVERYTHING_NO_SCHEDULING, &options, Utc::now())
        .await
        .unwrap();
    assert_eq!(
        (again.note_count, again.card_count, again.duplicate_notes),
        (0, 0, 11),
        "{again:?}"
    );
    assert!(again.event_ids.is_empty(), "{again:?}");
    assert_eq!(notes(&pool).await.len(), 11);

    // A deck of new notes and one imported before
    let mut package = LegacyPackage::new();
    package.note(1, BASIC, &["front", "back"], &[0]);
    let package = package.build().await;
    let once = import_apkg(&pool, &package, &options, Utc::now())
        .await
        .unwrap();
    assert_eq!((once.note_count, once.duplicate_notes), (1, 0));
    let twice = import_apkg(&pool, &package, &options, Utc::now())
        .await
        .unwrap();
    assert_eq!((twice.note_count, twice.duplicate_notes), (0, 1));
    // A dry run says so too
    let dry = import_apkg(
        &pool,
        &package,
        &ImportApkgOptions {
            dry_run: true,
            ..ImportApkgOptions::default()
        },
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!((dry.note_count, dry.duplicate_notes), (0, 1));
}

/// The cards of a note, as the Markdown parser makes them: their own clozes' text, in order
fn card_answers(data: &str) -> Vec<Vec<String>> {
    let parsers = crate::parsers::get_all_parsers();
    let parser = crate::parsers::find_parser("markdown", &parsers).unwrap();
    crate::parsers::get_cards(parser.as_ref(), None, data, false, false)
        .unwrap()
        .into_iter()
        .map(|card| {
            let mut answers = Vec::new();
            let mut depth = 0usize;
            let mut current = String::new();
            for part in &card.data {
                match part {
                    crate::parsers::NotePart::ClozeStart(_) => depth += 1,
                    crate::parsers::NotePart::ClozeEnd(_) => {
                        depth -= 1;
                        if depth == 0 {
                            // Other cards' clozes inside show as their text
                            let other = crate::helpers::get_or_compile_regex(
                                r"\{\{(?:\[[^\]]*\])? ?| ?\}\}",
                            )
                            .unwrap();
                            let answer = other.replace_all(&current, "").trim().to_string();
                            current.clear();
                            answers.push(answer);
                        }
                    }
                    crate::parsers::NotePart::ClozeData(text, _) if depth > 0 => {
                        current.push_str(text);
                    }
                    crate::parsers::NotePart::SurroundingData(text) if depth > 0 => {
                        current.push_str(text);
                    }
                    _ => {}
                }
            }
            answers
        })
        .collect()
}

#[sqlx::test]
async fn fields_mean_what_anki_showed(_pool: SqlitePool) {
    for (format, bytes) in ALL {
        let (pool, _) = import(bytes, &ImportApkgOptions::default()).await;
        let notes = notes(&pool).await;

        // Formatting and lines
        let basic = find(&notes, "Mitochondria");
        assert!(
            basic
                .data
                .starts_with("What organelle is this? ![](spares-media/images/cell-"),
            "{format}: {}",
            basic.data
        );
        assert!(
            basic
                .data
                .contains(".png)\n\n**Hint**: energy\n\n{{[o:1] Mitochondria }}"),
            "{format}: {}",
            basic.data
        );

        // Text that would be markup: one card, not a cloze of `{{double braces}}`
        let html = find(&notes, "Prices");
        assert_eq!(
            html.data,
            "Prices: \\$5 and \\$10 & a\n\n- first\n- second\n\na \\*literal\\* star and \
             \\{{double braces\\}}\n\n{{[o:1] \\<tag>  done }}",
            "{format}"
        );
        assert_eq!(html.cards.len(), 1, "{format}");

        // Clozes: hints, math, a number written twice (one card of two clozes), a gap in the
        // numbers, and a cloze inside display math
        let cloze = find(&notes, "derivative");
        assert_eq!(cloze.cards.len(), 3, "{format}: {}", cloze.data);
        assert_eq!(
            card_answers(&cloze.data),
            [
                vec!["$2x$".to_string(), "by the power rule".to_string()],
                vec!["$\\cos x$".to_string()],
                vec!["$\\displaystyle \\frac{1}{2}$".to_string()],
            ],
            "{format}: {}",
            cloze.data
        );
        assert!(
            cloze.data.contains("h:power rule"),
            "{format}: {}",
            cloze.data
        );
        assert!(
            cloze.data.ends_with("\n\nFrom *Calculus*, chapter 3"),
            "{format}: {}",
            cloze.data
        );

        // A cloze inside inline math, nested clozes, and a hint after a second `::`
        let math = find(&notes, "Pythagoras");
        assert_eq!(math.cards.len(), 4, "{format}: {}", math.data);
        assert_eq!(
            card_answers(&math.data),
            [
                vec!["$b^2$".to_string()],
                vec!["outer inner text".to_string()],
                vec!["inner".to_string()],
                vec!["a".to_string()],
            ],
            "{format}: {}",
            math.data
        );
        assert!(math.data.contains("h:b::c"), "{format}: {}", math.data);

        // `::` in an answer is where Anki puts the hint, and an image in a cloze
        let cpp = find(&notes, "C++");
        assert!(
            cpp.data.starts_with("In C++, {{[h:vector;o:1] std }}")
                || cpp.data.starts_with("In C++, {{[o:1;h:vector] std }}"),
            "{format}: {}",
            cpp.data
        );
        assert!(
            cpp.data.contains("![](spares-media/images/my-diagram-"),
            "{format}: {}",
            cpp.data
        );
    }
}

#[sqlx::test]
async fn image_occlusions_become_spares_image_occlusions(_pool: SqlitePool) {
    for (format, bytes) in ALL {
        let (pool, response) = import(bytes, &ImportApkgOptions::default()).await;
        let notes = notes(&pool).await;
        let occlusion = find(&notes, "Label the parts");
        // The header, then the image occlusion
        assert!(
            occlusion
                .data
                .starts_with("Label the parts\n\n<!--- spares: image occlusion start --->"),
            "{format}: {}",
            occlusion.data
        );
        // Anki's c1 and c2
        assert_eq!(occlusion.cards.len(), 2, "{format}: {}", occlusion.data);
        assert_eq!(occlusion.tags, ["anatomy"], "{format}");
        // Every shape has `oi=1`, which hides the other cards' shapes: spares' default
        assert!(
            occlusion
                .data
                .contains(r#"front_conceal = "all_groupings""#),
            "{format}: {}",
            occlusion.data
        );

        // The clozes SVG, the size of the 200 x 100 image, with Anki's fractions as pixels
        let re = crate::helpers::get_or_compile_regex(r#"clozes_filepath = "([^"]+)""#).unwrap();
        let caps = re.captures(occlusion.data.as_str()).unwrap().unwrap();
        let path = crate::parsers::media_paths::resolve_portable_media_path(&caps[1])
            .unwrap_or_else(|| caps[1].into());
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(
            svg.contains(r#"width="200" height="100""#),
            "{format}: {svg}"
        );
        assert!(
            svg.contains(r#"data-cloze-settings="o:1" x="20" y="10" width="60" height="20""#),
            "{format}: {svg}"
        );
        assert!(
            svg.contains(r#"data-cloze-settings="o:2" cx="120" cy="60" rx="20" ry="10""#),
            "{format}: {svg}"
        );
        // Counted with the other media
        assert_eq!(response.media_count, 4, "{format}");
    }
}

#[sqlx::test]
async fn image_occlusions_that_cant_be_drawn_are_skipped_with_a_warning(_pool: SqlitePool) {
    const IO: i64 = 600;
    let mut package = LegacyPackage::new();
    package.model(
        IO,
        "Image Occlusion",
        1,
        &["Occlusion", "Image", "Header", "Back Extra", "Comments"],
        &["{{cloze:Occlusion}}"],
    );
    let rect = "{{c1::image-occlusion:rect:left=.1:top=.1:width=.2:height=.2:oi=1}}";
    // No image in the package, no image at all, an image that isn't one, and no shapes
    package.note(1, IO, &[rect, r#"<img src="gone.png">"#, "", "", ""], &[0]);
    package.note(2, IO, &[rect, "", "", "", ""], &[0]);
    package.note(3, IO, &[rect, r#"<img src="bad.png">"#, "", "", ""], &[0]);
    package.note(
        4,
        IO,
        &["{{c1::text}}", r#"<img src="bad.png">"#, "", "", ""],
        &[0],
    );
    package
        .media
        .push(("bad.png".to_string(), b"not an image".to_vec()));
    let (_, response) = import(&package.build().await, &ImportApkgOptions::default()).await;
    assert_eq!(
        (response.note_count, response.skipped_notes),
        (0, 4),
        "{response:?}"
    );
    for (i, why) in [
        "isn't in the package",
        "has no image",
        "can't be read",
        "has no shapes",
    ]
    .iter()
    .enumerate()
    {
        assert!(
            response
                .warnings
                .iter()
                .any(|w| w.contains(&format!("note {}", i + 1)) && w.contains(why)),
            "{why}: {response:?}"
        );
    }
}

#[sqlx::test]
async fn decks_and_tags_become_tags(_pool: SqlitePool) {
    for (format, bytes) in ALL {
        let (pool, _) = import(
            bytes,
            &ImportApkgOptions {
                tag: Some("from::anki".to_string()),
                ..ImportApkgOptions::default()
            },
        )
        .await;
        let notes = notes(&pool).await;
        // `::` is spares' `:`, and the Default deck is no tag
        assert_eq!(
            find(&notes, "Mitochondria").tags,
            ["Science:Biology", "bio:cells", "from:anki", "vocab"],
            "{format}"
        );
        assert_eq!(
            find(&notes, "2 + 2").tags,
            ["from:anki", "math"],
            "{format}"
        );
        // The reversed note's forward card is in a filtered deck, which is no tag: its home deck
        // is. Without scheduling, Anki exports the filtered deck as a deck like any other, with
        // the card in it, as importing it into Anki would show.
        let expected: &[&str] = if bytes == EVERYTHING_NO_SCHEDULING {
            &[
                "Filtered-(spares-fixture)",
                "Languages:French",
                "french",
                "from:anki",
            ]
        } else {
            &["Languages:French", "french", "from:anki"]
        };
        assert_eq!(find(&notes, "bonjour").tags, expected, "{format}");
    }
}

#[sqlx::test]
async fn cards_keep_their_flags_states_and_reviews(_pool: SqlitePool) {
    for (format, bytes) in SCHEDULED {
        let (pool, response) = import(bytes, &ImportApkgOptions::default()).await;
        // 4 ratings of the Basic card, 1 of the reversed note's forward card, 1 of the first
        // cloze, but not the set due date of the fourth (a manual reschedule)
        assert_eq!(response.review_count, 6, "{format}: {response:?}");
        let notes = notes(&pool).await;

        let basic = &find(&notes, "Mitochondria").cards[0];
        assert_eq!((basic.flag, basic.reviews), (1, 4), "{format}: {basic:?}");
        assert_ne!(basic.state, 0, "{format}: reviewed, so not new");
        assert!((basic.desired_retention - 0.85).abs() < 1e-9, "{format}");

        // Anki's forward card (ord 0) asks the back: spares' card 2
        let reversed = &find(&notes, "bonjour").cards;
        assert_eq!(
            (
                reversed[1].flag,
                reversed[1].reviews,
                reversed[1].special_state
            ),
            (4, 1, None),
            "{format}: {reversed:?}"
        );
        // Its reverse was suspended
        assert_eq!(
            (reversed[0].special_state, reversed[0].reviews),
            (Some(1), 0),
            "{format}: {reversed:?}"
        );

        let cloze = &find(&notes, "derivative").cards;
        assert_eq!(
            (cloze[0].flag, cloze[0].reviews),
            (7, 1),
            "{format}: {cloze:?}"
        );
        // Buried by hand (queue -3)
        assert!(
            matches!(cloze[1].special_state, Some(2 | 3)),
            "{format}: {cloze:?}"
        );
    }
}

#[sqlx::test]
async fn without_history_cards_are_new_but_keep_their_flags_and_states(_pool: SqlitePool) {
    for (format, bytes) in SCHEDULED {
        let (pool, response) = import(
            bytes,
            &ImportApkgOptions {
                with_history: false,
                // Which would give them their deck's desired retention
                with_settings: false,
                ..ImportApkgOptions::default()
            },
        )
        .await;
        assert_eq!(response.review_count, 0, "{format}");
        let notes = notes(&pool).await;
        for note in &notes {
            for card in &note.cards {
                assert_eq!((card.state, card.reviews), (0, 0), "{format}: {note:?}");
                assert!(
                    (card.desired_retention - crate::model::DEFAULT_DESIRED_RETENTION).abs() < 1e-9,
                    "{format}: {note:?}"
                );
            }
        }
        let basic = &find(&notes, "Mitochondria").cards[0];
        assert_eq!(basic.flag, 1, "{format}");
        let reversed = &find(&notes, "bonjour").cards;
        assert_eq!(
            (reversed[0].special_state, reversed[1].flag),
            (Some(1), 4),
            "{format}"
        );
    }
}

/// A whole collection with options and preferences of its own (`build_settings` in
/// `make_fixtures.py`), in both of Anki's formats, and its decks as a package of decks
const COLLECTION: &[u8] = include_bytes!("../../../../tests/fixtures/anki/settings.colpkg");
const COLLECTION_LEGACY: &[u8] =
    include_bytes!("../../../../tests/fixtures/anki/settings_legacy.colpkg");
const DECKS_WITH_OPTIONS: &[u8] = include_bytes!("../../../../tests/fixtures/anki/settings.apkg");

const COLLECTIONS: [(&str, &[u8]); 2] = [("default", COLLECTION), ("legacy", COLLECTION_LEGACY)];

fn whole_collection() -> ImportApkgOptions {
    ImportApkgOptions {
        collection: true,
        ..ImportApkgOptions::default()
    }
}

async fn settings_text(pool: &SqlitePool) -> String {
    let mut conn = pool.acquire().await.unwrap();
    crate::settings::read_text(&mut conn)
        .await
        .unwrap()
        .unwrap_or_default()
}

#[sqlx::test]
async fn a_collection_brings_its_settings(_pool: SqlitePool) {
    for (format, bytes) in COLLECTIONS {
        let (pool, response) = import(bytes, &whole_collection()).await;
        assert_eq!(response.note_count, 7, "{format}: {response:?}");
        assert!(response.settings_kept.is_empty(), "{format}: {response:?}");
        assert!(response.warnings.is_empty(), "{format}: {response:?}");
        let text = settings_text(&pool).await;
        let config = crate::config::parse_external_config(&text).unwrap();
        let seconds = chrono::Duration::seconds;

        // Preferences
        assert_eq!(config.day_starts_at, 5, "{format}");
        assert_eq!(config.queue.learn_ahead_limit, seconds(1800), "{format}");
        assert_eq!(config.queue.timebox, Some(seconds(900)), "{format}");
        assert!(config.new_cards_ignore_review_limit, "{format}");
        assert!(!config.load_balance, "{format}");

        // The options most cards use, for what is set once
        assert_eq!(config.fsrs_parameters.len(), 21, "{format}");
        assert!((config.fsrs_parameters[0] - 0.3).abs() < 1e-6, "{format}");
        assert!(text.contains("fsrs_parameters = [0.3, 1.2931, "), "{text}");
        assert_eq!(
            config.learning_steps,
            [seconds(60), seconds(300), seconds(1800)],
            "{format}"
        );
        // Without its step of a day
        assert_eq!(config.relearning_steps, [seconds(600)], "{format}");
        assert_eq!(config.maximum_interval, chrono::Duration::days(365));
        assert_eq!(config.maximum_answer_time, Some(seconds(45)), "{format}");
        assert_eq!(config.leech.lapses_threshold, 6, "{format}");
        assert_eq!(config.leech.action, crate::config::LeechAction::Suspend);
        assert_eq!(
            config.queue.review_order,
            crate::config::ReviewOrder::Retrievability
        );
        assert_eq!(
            config.queue.new_order,
            crate::config::NewCardOrder::RandomNote
        );
        assert_eq!(
            config.queue.new_review_mix,
            crate::config::NewReviewMix::ReviewsFirst
        );
        let days = &config.easy_days.days_to_workload_percentage;
        // A normal day is the default, so it isn't written
        assert_eq!(
            (
                days.get(&chrono::Weekday::Fri),
                days.get(&chrono::Weekday::Sat)
            ),
            (None, Some(&0.5)),
            "{format}"
        );
        assert!(days[&chrono::Weekday::Sun].abs() < 1e-9, "{format}");
        assert_eq!(
            config.fsrs_optimizer_ignore_reviews_before,
            chrono::NaiveDate::from_ymd_opt(2024, 1, 31)
        );
        // 30 + 5 + 3, which caps the presets'
        assert_eq!(config.new_cards_daily_limit, 38, "{format}");
        assert_eq!(config.reviews_daily_limit, u32::MAX, "{format}");

        // A preset for each deck whose options aren't its parent's, subdecks first
        let presets = &config.queue.presets;
        assert_eq!(
            presets.keys().collect::<Vec<_>>(),
            ["Languages:German:Exam", "History", "Languages"],
            "{format}: {text}"
        );
        let exam = &presets["Languages:German:Exam"];
        assert_eq!(exam.tags, ["Languages:German:Exam"], "{format}");
        assert_eq!(
            (exam.new_cards_daily_limit, exam.reviews_daily_limit),
            (Some(5), Some(50)),
            "{format}"
        );
        assert_eq!(exam.learning_steps, Some(vec![seconds(900)]), "{format}");
        assert_eq!(exam.review_order, None, "{format}: no such order");
        // Its own limit, over its options' 20
        assert_eq!(presets["History"].new_cards_daily_limit, Some(3));
        assert_eq!(presets["History"].reviews_daily_limit, Some(200));
        // What the collection's settings say isn't repeated, and 9999 reviews are no limit
        let languages = &presets["Languages"];
        assert_eq!(languages.new_cards_daily_limit, Some(30), "{format}");
        assert_eq!(
            (languages.reviews_daily_limit, &languages.learning_steps),
            (None, &None),
            "{format}"
        );

        // What spares has no place for is said
        let notes = response.settings_notes.join("\n");
        for said in [
            "FSRS parameters for 2",
            "Steps of a day",
            "ascending intervals",
            "taken from the deck options `Languages`, and `Exam` has others: maximum interval",
        ] {
            assert!(notes.contains(said), "{format}: {said}: {notes}");
        }
        assert!(
            response
                .settings_set
                .contains(&"fsrs_parameters = [21 numbers]".to_string()),
            "{format}: {response:?}"
        );
    }
}

#[sqlx::test]
async fn cards_keep_their_decks_retention_due_day_and_creation(_pool: SqlitePool) {
    for (format, bytes) in COLLECTIONS {
        let (pool, _) = import(bytes, &whole_collection()).await;
        let imported = notes(&pool).await;
        let retention = |needle: &str| find(&imported, needle).cards[0].desired_retention;
        // Of new cards, and of a subdeck with other options
        assert!((retention("eins") - 0.92).abs() < 1e-9, "{format}");
        assert!((retention("Prüfung") - 0.95).abs() < 1e-9, "{format}");
        assert!((retention("1066") - 0.9).abs() < 1e-9, "{format}");

        // Reviewed once, then set to be due 40 days later
        let (reviewed_at, due, state): (i64, i64, i64) = sqlx::query_as(
            "SELECT rl.reviewed_at, c.due, c.state FROM card c JOIN note n ON n.id = c.note_id
             JOIN review_log rl ON rl.card_id = c.id AND rl.kind = 0
             WHERE n.data LIKE 'un%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((due - reviewed_at + 43_200) / 86_400, 40, "{format}");
        assert_ne!(state, 0, "{format}");
        // Reviewed, then reset: new, with its review kept
        let reset = &find(&imported, "deux").cards[0];
        assert_eq!((reset.state, reset.reviews), (0, 1), "{format}: {reset:?}");

        // Created when Anki's was
        let created: Vec<(i64, i64, String)> = sqlx::query_as(
            "SELECT n.created_at, c.created_at, n.custom_data ->> '$.\"anki-apkg-note-id\"'
             FROM note n JOIN card c ON c.note_id = n.id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        for (note, card, anki_id) in created {
            assert_eq!(note, anki_id.parse::<i64>().unwrap() / 1000, "{format}");
            assert_eq!(card, note, "{format}");
        }
    }
}

#[sqlx::test]
async fn a_package_of_decks_only_brings_presets(_pool: SqlitePool) {
    let (pool, response) = import(DECKS_WITH_OPTIONS, &ImportApkgOptions::default()).await;
    let config = crate::config::parse_external_config(&settings_text(&pool).await).unwrap();
    let default = crate::config::SparesExternalConfig::default();
    assert_eq!(config.day_starts_at, default.day_starts_at);
    assert_eq!(config.maximum_interval, default.maximum_interval);
    assert_eq!(config.new_cards_daily_limit, default.new_cards_daily_limit);
    assert!(config.fsrs_parameters.is_empty(), "{response:?}");
    let languages = &config.queue.presets["Languages"];
    // Compared with the collection's settings, not Anki's
    assert_eq!(
        languages.learning_steps.as_ref().map(Vec::len),
        Some(3),
        "{response:?}"
    );
    assert!(config.queue.presets.contains_key("Languages:German:Exam"));
    // The collection's limit of 20 is under the deck's 30
    assert!(
        response
            .settings_notes
            .iter()
            .any(|n| n.contains("new_cards_daily_limit")),
        "{response:?}"
    );

    // Or none at all
    let options = ImportApkgOptions {
        with_settings: false,
        ..whole_collection()
    };
    let (pool, response) = import(COLLECTION, &options).await;
    assert_eq!(settings_text(&pool).await, "");
    assert!(
        response.settings_set.is_empty() && response.settings_notes.is_empty(),
        "{response:?}"
    );
    let imported = notes(&pool).await;
    let eins = &find(&imported, "eins").cards[0];
    assert!((eins.desired_retention - 0.9).abs() < 1e-9, "{eins:?}");
}

#[sqlx::test]
async fn settings_the_collection_has_are_kept(_pool: SqlitePool) {
    let pool = collection().await;
    let mine = "# mine\nday_starts_at = 3\nload_balance = false\n\n[queue.presets.first]\n\
                tags = [\"x\"]\n\n[queue.presets.History]\ntags = [\"past\"]\n";
    crate::settings::replace(&pool, mine).await.unwrap();

    // A dry run says the same, and changes nothing
    let dry_run = ImportApkgOptions {
        dry_run: true,
        ..whole_collection()
    };
    let dry = import_apkg(&pool, COLLECTION, &dry_run, Utc::now())
        .await
        .unwrap();
    assert_eq!(settings_text(&pool).await, mine);
    let real = import_apkg(&pool, COLLECTION, &whole_collection(), Utc::now())
        .await
        .unwrap();
    assert_eq!(dry.settings_set, real.settings_set);
    assert_eq!(dry.settings_kept, real.settings_kept);
    assert_eq!(dry.settings_notes, real.settings_notes);

    assert_eq!(
        real.settings_kept,
        ["day_starts_at = 3 (Anki has 5)", "queue.presets.History"]
    );
    let text = settings_text(&pool).await;
    assert!(text.starts_with("# mine\nday_starts_at = 3\n"), "{text}");
    let config = crate::config::parse_external_config(&text).unwrap();
    assert_eq!(config.queue.presets["History"].tags, ["past"]);
    // The collection's presets still come first
    assert_eq!(
        config.queue.presets.keys().collect::<Vec<_>>(),
        ["first", "History", "Languages:German:Exam", "Languages"],
        "{text}"
    );

    // One undo takes back the notes and the settings
    assert_eq!(real.event_ids.len(), 1, "{real:?}");
    let undo = |event_id| crate::schema::undo::UndoEventRequest {
        event_id: Some(event_id),
        undo_group: true,
    };
    crate::api::undo::undo_event(&pool, undo(real.event_ids[0]))
        .await
        .unwrap();
    assert_eq!(counts(&pool).await, (0, 0, 0));
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0, "due dates and resets are taken back too");
    let after = crate::config::parse_external_config(&settings_text(&pool).await).unwrap();
    assert_eq!(after.queue.presets.len(), 2);
    assert_eq!((after.day_starts_at, after.maximum_answer_time), (3, None));
}

#[sqlx::test]
async fn settings_come_with_notes_imported_before(_pool: SqlitePool) {
    let pool = collection().await;
    let without = ImportApkgOptions {
        with_settings: false,
        ..whole_collection()
    };
    import_apkg(&pool, COLLECTION, &without, Utc::now())
        .await
        .unwrap();
    let again = import_apkg(&pool, COLLECTION, &whole_collection(), Utc::now())
        .await
        .unwrap();
    assert_eq!((again.note_count, again.duplicate_notes), (0, 7));
    assert!(!again.settings_set.is_empty(), "{again:?}");
    // Undone on their own
    assert_eq!(again.event_ids.len(), 1, "{again:?}");
}

#[sqlx::test]
async fn an_import_failing_partway_leaves_no_settings(_pool: SqlitePool) {
    let pool = collection().await;
    super::apkg::fail_point::fail_after_reviews(Some(1));
    let failed = import_apkg(&pool, COLLECTION, &whole_collection(), Utc::now()).await;
    super::apkg::fail_point::fail_after_reviews(None);
    assert!(failed.is_err());
    assert_eq!(counts(&pool).await, (0, 0, 0));
    let config = crate::config::parse_external_config(&settings_text(&pool).await).unwrap();
    assert_eq!(config.day_starts_at, 4);
    assert!(config.queue.presets.is_empty());
}

/// A card of a [`LegacyPackage`]: (id, note, deck, home deck, ord, queue, flags, data)
type CardRow = (i64, i64, i64, i64, i64, i64, i64, String);

/// An Anki package of the legacy schema, with note types, decks and media as JSON, built row by
/// row.
#[derive(Default)]
struct LegacyPackage {
    models: serde_json::Map<String, Value>,
    decks: serde_json::Map<String, Value>,
    notes: Vec<(i64, i64, String, String)>,
    cards: Vec<CardRow>,
    /// (id = time in ms, card, ease, interval, type)
    revlog: Vec<(i64, i64, i64, i64, i64)>,
    media: Vec<(String, Vec<u8>)>,
    /// The collection's file name in the zip
    collection_name: &'static str,
}

const BASIC: i64 = 100;
const CLOZE: i64 = 300;

impl LegacyPackage {
    /// With Basic and Cloze note types, and the Default deck
    fn new() -> Self {
        let mut package = Self {
            collection_name: "collection.anki21",
            ..Self::default()
        };
        package.model(BASIC, "Basic", 0, &["Front", "Back"], &["{{Front}}"]);
        package.model(
            CLOZE,
            "Cloze",
            1,
            &["Text", "Back Extra"],
            &["{{cloze:Text}}"],
        );
        package.deck(1, "Default", false);
        package
    }

    fn model(&mut self, id: i64, name: &str, kind: i64, fields: &[&str], qfmts: &[&str]) {
        self.models.insert(
            id.to_string(),
            json!({
                "id": id, "name": name, "type": kind,
                "flds": fields.iter().map(|f| json!({"name": f})).collect::<Vec<_>>(),
                "tmpls": qfmts.iter().map(|q| json!({"qfmt": q, "afmt": ""})).collect::<Vec<_>>(),
            }),
        );
    }

    fn deck(&mut self, id: i64, name: &str, filtered: bool) {
        self.decks.insert(
            id.to_string(),
            json!({"id": id, "name": name, "dyn": i64::from(filtered)}),
        );
    }

    /// A note of `model` with `fields`, and a new card of each of `ords` in the Default deck
    fn note(&mut self, id: i64, model: i64, fields: &[&str], ords: &[i64]) {
        self.notes
            .push((id, model, fields.join("\u{1f}"), String::new()));
        for &ord in ords {
            self.cards
                .push((id * 10 + ord, id, 1, 0, ord, 0, 0, "{}".to_string()));
        }
    }

    async fn build(&self) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("collection.anki2");
        let anki = SqlitePool::connect(&format!("sqlite://{}?mode=rwc", path.display()))
            .await
            .unwrap();
        for stmt in [
            "CREATE TABLE col (id integer primary key, crt integer, mod integer, scm integer, ver integer, dty integer, usn integer, ls integer, conf text, models text, decks text, dconf text, tags text)",
            "CREATE TABLE notes (id integer primary key, guid text, mid integer, mod integer, usn integer, tags text, flds text, sfld integer, csum integer, flags integer, data text)",
            "CREATE TABLE cards (id integer primary key, nid integer, did integer, ord integer, mod integer, usn integer, type integer, queue integer, due integer, ivl integer, factor integer, reps integer, lapses integer, left integer, odue integer, odid integer, flags integer, data text)",
            "CREATE TABLE revlog (id integer primary key, cid integer, usn integer, ease integer, ivl integer, lastIvl integer, factor integer, time integer, type integer)",
        ] {
            sqlx::query(stmt).execute(&anki).await.unwrap();
        }
        sqlx::query("INSERT INTO col VALUES (1, 0, 0, 0, 11, 0, 0, 0, '{}', ?, ?, '{}', '{}')")
            .bind(Value::Object(self.models.clone()).to_string())
            .bind(Value::Object(self.decks.clone()).to_string())
            .execute(&anki)
            .await
            .unwrap();
        for (id, mid, flds, tags) in &self.notes {
            sqlx::query("INSERT INTO notes VALUES (?, ?, ?, 0, 0, ?, ?, 0, 0, 0, '')")
                .bind(id)
                .bind(format!("guid{id}"))
                .bind(mid)
                .bind(tags)
                .bind(flds)
                .execute(&anki)
                .await
                .unwrap();
        }
        for (id, nid, did, odid, ord, queue, flags, data) in &self.cards {
            sqlx::query(
                "INSERT INTO cards VALUES (?, ?, ?, ?, 0, 0, 0, ?, 0, 0, 0, 0, 0, 0, 0, ?, ?, ?)",
            )
            .bind(id)
            .bind(nid)
            .bind(did)
            .bind(ord)
            .bind(queue)
            .bind(odid)
            .bind(flags)
            .bind(data)
            .execute(&anki)
            .await
            .unwrap();
        }
        for (id, cid, ease, ivl, kind) in &self.revlog {
            sqlx::query("INSERT INTO revlog VALUES (?, ?, 0, ?, ?, 0, 2500, 5000, ?)")
                .bind(id)
                .bind(cid)
                .bind(ease)
                .bind(ivl)
                .bind(kind)
                .execute(&anki)
                .await
                .unwrap();
        }
        anki.close().await;
        let collection = std::fs::read(&path).unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(self.collection_name, options).unwrap();
        zip.write_all(&collection).unwrap();
        let mut index = serde_json::Map::new();
        for (i, (name, bytes)) in self.media.iter().enumerate() {
            zip.start_file(i.to_string(), options).unwrap();
            zip.write_all(bytes).unwrap();
            index.insert(i.to_string(), Value::String(name.clone()));
        }
        zip.start_file("media", options).unwrap();
        zip.write_all(Value::Object(index).to_string().as_bytes())
            .unwrap();
        zip.finish().unwrap().into_inner()
    }
}

/// A zip of `entries`
fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[sqlx::test]
async fn a_newer_package_spares_cant_read_is_an_error_not_an_empty_import(_pool: SqlitePool) {
    // The note Anki writes into the `collection.anki2` of its newer packages
    let mut placeholder = LegacyPackage::new();
    placeholder.collection_name = "collection.anki2";
    placeholder.note(
        1,
        BASIC,
        &[
            "Please update to the latest Anki version, then import the .colpkg/.apkg file again.",
            "",
        ],
        &[0],
    );
    let placeholder = placeholder.build().await;
    let mut zip = zip::ZipArchive::new(Cursor::new(placeholder)).unwrap();
    let mut anki2 = Vec::new();
    std::io::Read::read_to_end(&mut zip.by_name("collection.anki2").unwrap(), &mut anki2).unwrap();

    // `collection.anki21b` that isn't zstd, as when `zstd` can't read it: the placeholder beside
    // it is no fallback
    let pool = collection().await;
    let newer = zip_of(&[
        ("collection.anki21b", b"not zstd"),
        ("collection.anki2", &anki2),
    ]);
    let error = import_apkg(&pool, &newer, &ImportApkgOptions::default(), Utc::now())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("zstd"), "{error}");

    // Only the placeholder
    let only = zip_of(&[("collection.anki2", &anki2)]);
    let error = import_apkg(&pool, &only, &ImportApkgOptions::default(), Utc::now())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("Support older Anki versions"), "{error}");
    let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM note")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(notes, 0);

    // No collection at all
    let error = import_apkg(
        &pool,
        &zip_of(&[]),
        &ImportApkgOptions::default(),
        Utc::now(),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(error.contains("collection.anki2"), "{error}");
    // Not a zip
    let error = import_apkg(&pool, b"PK nope", &ImportApkgOptions::default(), Utc::now())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("zip"), "{error}");
    // A collection that isn't SQLite
    let error = import_apkg(
        &pool,
        &zip_of(&[("collection.anki21", b"not a database")]),
        &ImportApkgOptions::default(),
        Utc::now(),
    )
    .await;
    assert!(error.is_err(), "{error:?}");
}

#[sqlx::test]
async fn skipped_notes_say_why(_pool: SqlitePool) {
    let mut package = LegacyPackage::new();
    package.note(1, BASIC, &["front", "back"], &[0]);
    package.note(2, BASIC, &["", ""], &[0]);
    package.note(3, CLOZE, &["no clozes here", ""], &[0]);
    let (pool, response) = import(&package.build().await, &ImportApkgOptions::default()).await;
    assert_eq!(
        (response.note_count, response.skipped_notes),
        (1, 2),
        "{response:?}"
    );
    assert_eq!(response.warnings.len(), 2, "{response:?}");
    assert!(response.warnings[0].contains("Anki note 2"), "{response:?}");
    assert!(response.warnings[1].contains("Anki note 3"), "{response:?}");
    assert!(response.warnings[1].contains("Cloze"), "{response:?}");
    assert_eq!(notes(&pool).await.len(), 1);
}

#[sqlx::test]
async fn note_types_are_read_by_their_templates(_pool: SqlitePool) {
    let mut package = LegacyPackage::new();
    // A reverse conditional on a field of another name than Basic (optional reversed card)'s
    package.model(
        400,
        "Vocab both ways",
        0,
        &["Word", "Meaning", "Notes", "Ask backwards"],
        &[
            "{{Word}}",
            "{{#Ask backwards}}{{Meaning}}{{/Ask backwards}}",
        ],
    );
    package.note(1, 400, &["Hund", "dog", "a note", "yes"], &[0, 1]);
    package.note(2, 400, &["Katze", "cat", "", ""], &[0]);
    // Three templates
    package.model(
        500,
        "Three ways",
        0,
        &["A", "B", "C"],
        &["{{A}}", "{{B}}", "{{C}}"],
    );
    package.note(3, 500, &["a", "b", "c"], &[0, 1, 2]);
    let (pool, response) = import(&package.build().await, &ImportApkgOptions::default()).await;
    assert_eq!(response.note_count, 3, "{response:?}");
    let notes = notes(&pool).await;
    assert_eq!(
        find(&notes, "Hund").data,
        "{{[o:1] Hund }}\n\n{{[o:2] dog\n\na note }}"
    );
    assert_eq!(find(&notes, "Katze").data, "Katze\n\n{{[o:1] cat }}");
    assert_eq!(response.warnings.len(), 1, "{response:?}");
    assert!(response.warnings[0].contains("Three ways"), "{response:?}");
}

/// What a collection holds, to compare before and after
async fn counts(pool: &SqlitePool) -> (i64, i64, i64) {
    let count = |sql: &'static str| async move {
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(pool)
            .await
            .unwrap()
    };
    (
        count("SELECT COUNT(*) FROM note").await,
        count("SELECT COUNT(*) FROM card").await,
        count("SELECT COUNT(*) FROM review_log WHERE kind = 0").await,
    )
}

#[sqlx::test]
async fn a_dry_run_says_what_the_import_would_do_and_does_nothing(_pool: SqlitePool) {
    for (format, bytes) in ALL {
        for with_history in [true, false] {
            let options = ImportApkgOptions {
                with_history,
                ..ImportApkgOptions::default()
            };
            let pool = collection().await;
            let dry = import_apkg(
                &pool,
                bytes,
                &ImportApkgOptions {
                    dry_run: true,
                    ..options.clone()
                },
                Utc::now(),
            )
            .await
            .unwrap();
            assert_eq!(counts(&pool).await, (0, 0, 0), "{format}");
            let events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM event")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(events, 0, "{format}");
            let real = import_apkg(&pool, bytes, &options, Utc::now())
                .await
                .unwrap();
            assert_eq!(
                (
                    dry.note_count,
                    dry.card_count,
                    dry.review_count,
                    dry.media_count,
                    dry.skipped_notes,
                    dry.duplicate_notes
                ),
                (
                    real.note_count,
                    real.card_count,
                    real.review_count,
                    real.media_count,
                    real.skipped_notes,
                    real.duplicate_notes
                ),
                "{format}, history {with_history}: {dry:?} {real:?}"
            );
            assert_eq!(dry.warnings, real.warnings, "{format}");
            assert_eq!(dry.parsers_added, real.parsers_added, "{format}");
        }
    }
    // Notes that make no cards, and reviews of cards that aren't made, aren't counted either
    let mut package = LegacyPackage::new();
    package.note(1, BASIC, &["front", "back"], &[0]);
    package.note(2, CLOZE, &["{{c1::a}}", ""], &[0, 1]);
    package.revlog.push((1_700_000_000_000, 10, 3, 1, 0));
    package.revlog.push((1_700_000_100_000, 20, 3, 1, 0));
    // Anki card 21 (ord 1, a `c2` the note no longer has)
    package.revlog.push((1_700_000_200_000, 21, 3, 1, 0));
    let package = package.build().await;
    let pool = collection().await;
    let dry_run = ImportApkgOptions {
        dry_run: true,
        ..ImportApkgOptions::default()
    };
    let dry = import_apkg(&pool, &package, &dry_run, Utc::now())
        .await
        .unwrap();
    let real = import_apkg(&pool, &package, &ImportApkgOptions::default(), Utc::now())
        .await
        .unwrap();
    assert_eq!((dry.card_count, dry.review_count), (2, 2), "{dry:?}");
    assert_eq!((real.card_count, real.review_count), (2, 2), "{real:?}");
}

#[sqlx::test]
async fn one_undo_takes_back_the_whole_import(_pool: SqlitePool) {
    for (format, bytes) in SCHEDULED {
        let pool = collection().await;
        let imported = import_apkg(&pool, bytes, &ImportApkgOptions::default(), Utc::now())
            .await
            .unwrap();
        assert_eq!(imported.event_ids.len(), 1, "{format}: {imported:?}");
        assert_eq!(counts(&pool).await, (11, 20, 6), "{format}");
        crate::api::undo::undo_event(
            &pool,
            crate::schema::undo::UndoEventRequest {
                event_id: Some(imported.event_ids[0]),
                undo_group: true,
            },
        )
        .await
        .unwrap();
        assert_eq!(counts(&pool).await, (0, 0, 0), "{format}");
        // And importing again after the undo imports them again
        let again = import_apkg(&pool, bytes, &ImportApkgOptions::default(), Utc::now())
            .await
            .unwrap();
        assert_eq!(
            (again.note_count, again.duplicate_notes),
            (11, 0),
            "{format}"
        );
    }
}

#[sqlx::test]
async fn an_import_failing_partway_leaves_nothing(_pool: SqlitePool) {
    let pool = collection().await;
    super::apkg::fail_point::fail_after_reviews(Some(3));
    let failed = import_apkg(
        &pool,
        EVERYTHING_LEGACY,
        &ImportApkgOptions::default(),
        Utc::now(),
    )
    .await;
    super::apkg::fail_point::fail_after_reviews(None);
    let error = failed.unwrap_err().to_string();
    assert!(error.contains("the test's failure"), "{error}");
    assert_eq!(counts(&pool).await, (0, 0, 0));
    // So it can be imported again, completely
    let imported = import_apkg(
        &pool,
        EVERYTHING_LEGACY,
        &ImportApkgOptions::default(),
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!((imported.note_count, imported.review_count), (11, 6));
}

#[sqlx::test]
async fn cards_go_back_to_anki_and_come_back(_pool: SqlitePool) {
    use crate::api::note::export_cards::CardExportFormat;
    use crate::api::note::export_cards::ExportCardsRequest;
    use crate::api::note::export_cards::export_cards;

    let (pool, imported) = import(EVERYTHING_LEGACY, &ImportApkgOptions::default()).await;
    let exported = export_cards(
        &pool,
        ExportCardsRequest {
            query: String::new(),
            format: CardExportFormat::Apkg,
            with_history: true,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    // But the image occlusion's two cards, which a package can't hold
    assert_eq!(
        (exported.card_count, exported.cards_left_out),
        (imported.card_count - 2, 2)
    );
    let package = exported.bytes().unwrap();

    // What Anki gets: media named as Anki names them, in the package
    let mut zip = zip::ZipArchive::new(Cursor::new(package.clone())).unwrap();
    let mut media = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("media").unwrap(), &mut media).unwrap();
    let media: serde_json::Map<String, Value> = serde_json::from_str(&media).unwrap();
    let names: Vec<&str> = media.values().filter_map(Value::as_str).collect();
    assert!(
        names.iter().any(|n| n.starts_with("cell-")
            && std::path::Path::new(n).extension() == Some("png".as_ref())),
        "{names:?}"
    );
    assert!(
        names.iter().any(|n| n.starts_with("hello-")
            && std::path::Path::new(n).extension() == Some("mp3".as_ref())),
        "{names:?}"
    );
    let mut collection = Vec::new();
    std::io::Read::read_to_end(
        &mut zip.by_name("collection.anki2").unwrap(),
        &mut collection,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.anki2");
    std::fs::write(&path, collection).unwrap();
    let anki = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let fields: Vec<String> = sqlx::query_scalar("SELECT flds FROM notes")
        .fetch_all(&anki)
        .await
        .unwrap();
    let all = fields.join("\n");
    assert!(all.contains("<img src=\"cell-"), "{all}");
    assert!(all.contains("[sound:hello-"), "{all}");
    assert!(all.contains("Prices: $5 and $10"), "{all}");
    assert!(!all.contains("![]("), "{all}");
    // No card shows spares' clozes of the other cards, nested or beside math
    assert!(!all.contains("{{["), "{all}");
    let pythagoras: Vec<&String> = fields.iter().filter(|f| f.contains("Pythagoras")).collect();
    assert_eq!(pythagoras.len(), 4, "{pythagoras:?}");
    assert!(
        pythagoras
            .iter()
            .any(|f| f.contains("{{c1:: outer inner text }}")),
        "{pythagoras:?}"
    );
    assert!(
        pythagoras
            .iter()
            .any(|f| f.contains("outer {{c1:: inner }} text")),
        "{pythagoras:?}"
    );
    // Flags, the suspended and the buried card
    let states: Vec<(i64, i64)> = sqlx::query_as("SELECT queue, flags FROM cards")
        .fetch_all(&anki)
        .await
        .unwrap();
    for (queue, flags) in [(-1, 0), (-3, 0)] {
        assert!(states.contains(&(queue, flags)), "{states:?}");
    }
    for flag in [1, 4, 7] {
        assert!(states.iter().any(|(_, f)| *f == flag), "{states:?}");
    }
    anki.close().await;

    // And back into spares: a note per card, with the same reviews, flags and states
    let (again, response) = import(&package, &ImportApkgOptions::default()).await;
    assert_eq!(response.note_count, exported.card_count, "{response:?}");
    assert_eq!(response.skipped_notes, 0, "{response:?}");
    assert_eq!(response.review_count, imported.review_count, "{response:?}");
    let notes = notes(&again).await;
    let flags: Vec<i64> = notes
        .iter()
        .flat_map(|n| &n.cards)
        .map(|c| c.flag)
        .collect();
    for flag in [1, 4, 7] {
        assert!(flags.contains(&flag), "{flags:?}");
    }
    let states: Vec<Option<i64>> = notes
        .iter()
        .flat_map(|n| &n.cards)
        .map(|c| c.special_state)
        .collect();
    assert!(states.contains(&Some(1)), "{states:?}");
    assert!(states.contains(&Some(2)), "{states:?}");
    let prices = find(&notes, "Prices");
    assert!(prices.data.contains(r"\$5 and \$10"), "{}", prices.data);
    assert!(
        find(&notes, "Mitochondria")
            .data
            .contains("![](spares-media/images/cell-"),
        "{notes:#?}"
    );
}

/// Writes the package spares exports of [`EVERYTHING_LEGACY`]'s cards to `$SPARES_APKG_OUT`, for
/// `tests/fixtures/anki/check_export.py` to import into Anki:
///
/// ```sh
/// SPARES_APKG_OUT=/tmp/spares.apkg cargo test -p spares_core --lib writes_a_package -- --ignored
/// ```
#[sqlx::test]
#[ignore = "writes a file for Anki to check, by hand"]
async fn writes_a_package_for_anki_to_check(_pool: SqlitePool) {
    use crate::api::note::export_cards::CardExportFormat;
    use crate::api::note::export_cards::ExportCardsRequest;
    use crate::api::note::export_cards::export_cards;

    let out = std::env::var("SPARES_APKG_OUT").expect("SPARES_APKG_OUT");
    let (pool, _) = import(EVERYTHING_LEGACY, &ImportApkgOptions::default()).await;
    let exported = export_cards(
        &pool,
        ExportCardsRequest {
            query: String::new(),
            format: CardExportFormat::Apkg,
            with_history: true,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    std::fs::write(out, exported.bytes().unwrap()).unwrap();
}

/// How long a deck of `SPARES_APKG_BENCH_NOTES` notes (2000 by default) with 10 reviews a card
/// takes to import:
///
/// ```sh
/// cargo test --release -p spares_core --lib importing_a_large_deck -- --ignored --nocapture
/// ```
#[sqlx::test]
#[ignore = "a benchmark"]
async fn importing_a_large_deck(_pool: SqlitePool) {
    let notes: i64 = std::env::var("SPARES_APKG_BENCH_NOTES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(2000);
    let mut package = LegacyPackage::new();
    let day = 86_400_000;
    for i in 1..=notes {
        let front = format!("Question {i} with <b>bold</b> and \\(x^{i}\\)");
        let back = format!("Answer {i}");
        package.note(i, BASIC, &[front.as_str(), back.as_str()], &[0]);
        for review in 0..10 {
            package.revlog.push((
                1_600_000_000_000 + i * 1000 + review * 3 * day,
                i * 10,
                if review == 2 { 1 } else { 3 },
                1,
                1,
            ));
        }
    }
    let package = package.build().await;
    let pool = collection().await;
    let start = std::time::Instant::now();
    let response = import_apkg(&pool, &package, &ImportApkgOptions::default(), Utc::now())
        .await
        .unwrap();
    let elapsed = start.elapsed();
    assert_eq!(
        (response.note_count, response.review_count),
        (
            usize::try_from(notes).unwrap(),
            usize::try_from(notes * 10).unwrap()
        )
    );
    #[expect(clippy::cast_precision_loss, reason = "a rate")]
    let per_review = elapsed.as_secs_f64() * 1000.0 / (notes * 10) as f64;
    println!(
        "{notes} notes, {} reviews in {elapsed:?} ({per_review:.3} ms a review)",
        notes * 10
    );
}
