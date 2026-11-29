use std::sync::Arc;

use indoc::indoc;
use sqlx::SqlitePool;

use super::*;
use crate::api::undo::redo_event;
use crate::api::undo::undo_event;
use crate::collection::Collection;
use crate::collection::CollectionPaths;
use crate::config::read_external_config;
use crate::schema::undo::RedoEventRequest;
use crate::schema::undo::UndoEventRequest;

fn doc(text: &str) -> DocumentMut {
    text.parse().unwrap()
}

/// Runs `test` in a collection of its own, whose `config.toml` starts as `config` (or is missing)
/// and whose settings start as `settings` (or are missing).
async fn in_collection<F: std::future::Future<Output = ()>>(
    pool: &SqlitePool,
    config: Option<&str>,
    settings: Option<&str>,
    test: impl FnOnce(Arc<Collection>) -> F,
) {
    let root = tempfile::tempdir().unwrap();
    let paths = CollectionPaths::in_dir(root.path());
    std::fs::create_dir_all(&paths.config).unwrap();
    if let Some(config) = config {
        std::fs::write(paths.config_file(), config).unwrap();
    }
    if let Some(settings) = settings {
        write_text(&mut pool.acquire().await.unwrap(), settings)
            .await
            .unwrap();
    }
    let collection = Arc::new(Collection::new("settings", pool.clone(), paths));
    collection.scope(test(Arc::clone(&collection))).await;
    drop(root);
}

/// This machine's settings
const FILE: &str = indoc! {r#"
    audio_player = "mpv"

    [sync]
    url = "http://server:8080"
    replica = 0
"#};

/// The collection's settings
const SETTINGS: &str = indoc! {r#"
    # My settings
    new_cards_daily_limit = 15 # a few a day

    [queue]
    review_order = "retrievability"
"#};

#[test]
fn the_local_part_of_a_text_is_this_machines_keys() {
    let text = "new_cards_daily_limit = 15\naudio_player = \"mpv\"\n[sync]\nreplica = 0\n[queue]\nreview_order = \"due\"\n";
    let local = local_part(text).unwrap().to_string();
    assert!(!local.contains("new_cards_daily_limit"), "{local}");
    assert!(local.contains("[sync]"), "{local}");
    assert!(local.contains("audio_player"), "{local}");
    assert!(!local.contains("queue"), "{local}");
}

#[test]
fn an_overlay_sets_values_not_whole_tables() {
    let base = indoc! {r#"
        # mine
        [queue]
        review_order = "due"
        new_order = "random"
    "#};
    let over = doc("[queue]\nreview_order = \"retrievability\"\n");
    let text = overlay(base, &over).unwrap();
    assert!(text.contains("# mine"), "{text}");
    assert!(text.contains("new_order = \"random\""), "{text}");
    assert!(text.contains("review_order = \"retrievability\""), "{text}");
    assert!(!text.contains("\"due\""), "{text}");
}

#[test]
fn set_item_makes_tables_and_writes_into_inline_tables() {
    let mut d = doc("queue = { review_order = \"due\" }\n");
    set_item(
        &mut d,
        &["queue".into(), "new_order".into()],
        Some(parse_value("\"random\"").unwrap()),
    );
    set_item(
        &mut d,
        &["leech".into(), "lapses_threshold".into()],
        Some(parse_value("4").unwrap()),
    );
    let config = crate::config::parse_external_config(&d.to_string()).unwrap();
    assert_eq!(config.queue.new_order, crate::config::NewCardOrder::Random);
    assert_eq!(config.leech.lapses_threshold, 4);
    // Removing the last key of a table removes the table
    set_item(&mut d, &["leech".into(), "lapses_threshold".into()], None);
    assert!(!d.to_string().contains("leech"), "{d}");
}

#[test]
fn a_merge_takes_each_sides_changes_key_by_key() {
    let base =
        "new_cards_daily_limit = 20\nreviews_daily_limit = 200\n\n[leech]\nlapses_threshold = 8\n";
    let local = "# here\nnew_cards_daily_limit = 10\nreviews_daily_limit = 200\n\n[leech]\nlapses_threshold = 8\n";
    let remote = "new_cards_daily_limit = 20\nreviews_daily_limit = 300\nload_balance = false\n";
    let (merged, conflicts) = merge3(base, local, remote, Prefer::Local).unwrap();
    assert_eq!(conflicts, Vec::<String>::new());
    assert!(
        merged.contains("# here"),
        "this side's comments stay: {merged}"
    );
    let config = crate::config::parse_external_config(&merged).unwrap();
    assert_eq!(config.new_cards_daily_limit, 10);
    assert_eq!(config.reviews_daily_limit, 300);
    assert!(!config.load_balance);
    // Removed over there, and the table with it
    assert!(!merged.contains("leech"), "{merged}");
}

#[test]
fn a_key_both_sides_changed_takes_the_preferred_side() {
    let base = "new_cards_daily_limit = 20\n";
    let local = "new_cards_daily_limit = 10\n";
    let remote = "new_cards_daily_limit = 30\n";
    let (merged, conflicts) = merge3(base, local, remote, Prefer::Local).unwrap();
    assert_eq!(conflicts, ["new_cards_daily_limit"]);
    assert_eq!(merged, local);
    let (merged, _) = merge3(base, local, remote, Prefer::Remote).unwrap();
    assert!(merged.contains("30"), "{merged}");
    // The same change on both sides is no conflict
    let (_, conflicts) = merge3(base, local, local, Prefer::Remote).unwrap();
    assert_eq!(conflicts, Vec::<String>::new());
}

#[test]
fn changed_keys_ignore_formatting() {
    let keys = changed_keys(
        "a_value = [1, 2]\n[queue]\nreview_order = \"due\"\n",
        "a_value = [ 1,2 ] # same\n[queue]\nreview_order = \"random\"\n",
    )
    .unwrap();
    assert_eq!(keys, ["queue.review_order"]);
}

#[sqlx::test]
async fn a_collection_setting_in_config_toml_is_an_error(pool: SqlitePool) {
    in_collection(
        &pool,
        Some(&format!("new_cards_daily_limit = 5\n{FILE}")),
        Some(SETTINGS),
        |collection| async move {
            let file = format!("new_cards_daily_limit = 5\n{FILE}");
            let pool = collection.db.clone();
            let error = load(&pool).await.unwrap_err().to_string();
            assert!(
                error.contains("`new_cards_daily_limit`") && error.contains("spares config edit"),
                "{error}"
            );
            // Left as it is
            assert_eq!(
                std::fs::read_to_string(collection.paths.config_file()).unwrap(),
                file
            );
            let mut conn = pool.acquire().await.unwrap();
            assert_eq!(
                read_text(&mut conn).await.unwrap().as_deref(),
                Some(SETTINGS)
            );

            // Written there once the collection is open, it fails the next read
            std::fs::write(collection.paths.config_file(), FILE).unwrap();
            load(&pool).await.unwrap();
            assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 15);
            std::fs::write(collection.paths.config_file(), &file).unwrap();
            let error = read_external_config().unwrap_err().to_string();
            assert!(error.contains("`new_cards_daily_limit`"), "{error}");
        },
    )
    .await;
}

#[sqlx::test]
async fn without_any_settings_the_defaults_apply_and_nothing_is_written(pool: SqlitePool) {
    in_collection(&pool, None, None, |collection| async move {
        let pool = collection.db.clone();
        load(&pool).await.unwrap();
        let config = read_external_config().unwrap();
        let defaults = crate::config::SparesExternalConfig::default();
        assert_eq!(config.new_cards_daily_limit, defaults.new_cards_daily_limit);
        assert_eq!(config.learning_steps, defaults.learning_steps);
        assert!(!collection.paths.config_file().exists());
        let mut conn = pool.acquire().await.unwrap();
        assert_eq!(read_text(&mut conn).await.unwrap(), None);
    })
    .await;
}

#[sqlx::test]
async fn a_change_is_checked_logged_and_undone(pool: SqlitePool) {
    Box::pin(in_collection(
        &pool,
        Some(FILE),
        Some(SETTINGS),
        |collection| async move {
            let pool = collection.db.clone();
            // This machine's settings stay in config.toml
            let error = set_values(
                &pool,
                &[(vec!["sync".into(), "replica".into()], Some("3".into()))],
            )
            .await
            .unwrap_err();
            assert!(error.to_string().contains("this machine's"), "{error}");
            // An invalid value changes nothing
            let error = set_values(
                &pool,
                &[(vec!["new_cards_daily_limit".into()], Some("-1".into()))],
            )
            .await
            .unwrap_err();
            assert!(error.to_string().contains("the settings line 2"), "{error}");
            assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 15);

            let change = set_values(
                &pool,
                &[
                    (vec!["new_cards_daily_limit".into()], Some("25".into())),
                    (
                        vec!["leech".into(), "lapses_threshold".into()],
                        Some("4".into()),
                    ),
                ],
            )
            .await
            .unwrap();
            assert!(change.event_id.is_some());
            let config = read_external_config().unwrap();
            assert_eq!(config.new_cards_daily_limit, 25);
            assert_eq!(config.leech.lapses_threshold, 4);
            assert!(change.after.contains("# a few a day"), "{}", change.after);

            // A change that changes nothing isn't logged
            let same = set_values(
                &pool,
                &[(vec!["new_cards_daily_limit".into()], Some("25".into()))],
            )
            .await
            .unwrap();
            assert!(!same.changed() && same.event_id.is_none());

            let undone = undo_event(
                &pool,
                UndoEventRequest {
                    event_id: None,
                    undo_group: false,
                },
            )
            .await
            .unwrap()
            .expect("undone");
            let description = &undone.undone_events[0].description;
            assert!(description.contains("settings"), "{description}");
            let config = read_external_config().unwrap();
            assert_eq!(config.new_cards_daily_limit, 15);
            assert_eq!(config.leech.lapses_threshold, 8);

            redo_event(
                &pool,
                RedoEventRequest {
                    event_id: None,
                    redo_group: false,
                },
            )
            .await
            .unwrap()
            .expect("redone");
            assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 25);
        },
    ))
    .await;
}

#[sqlx::test]
async fn a_change_is_not_undone_over_a_later_one(pool: SqlitePool) {
    in_collection(&pool, Some(FILE), Some(SETTINGS), |collection| async move {
        let pool = collection.db.clone();
        let first = set_values(
            &pool,
            &[(vec!["new_cards_daily_limit".into()], Some("25".into()))],
        )
        .await
        .unwrap();
        // Another key changed since doesn't stand in the way
        replace(
            &pool,
            &format!("reviews_daily_limit = 100\n{}", first.after),
        )
        .await
        .unwrap();
        set_values(
            &pool,
            &[(vec!["new_cards_daily_limit".into()], Some("30".into()))],
        )
        .await
        .unwrap();
        let error = undo_event(
            &pool,
            UndoEventRequest {
                event_id: first.event_id,
                undo_group: false,
            },
        )
        .await
        .unwrap_err();
        assert!(
            error.to_string().contains("new_cards_daily_limit"),
            "{error}"
        );
        assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 30);
    })
    .await;
}

#[test]
fn an_overlay_onto_nothing_keeps_every_comment() {
    let over = doc(indoc! {r#"
        # My settings
        load_balance = true # yes

        # How cards come
        [queue]
        # first the due ones
        review_order = "due"
    "#});
    assert_eq!(overlay("", &over).unwrap(), over.to_string());
}

#[test]
fn setting_a_value_keeps_the_comments_around_it() {
    let mut d = doc(
        "# My settings\nnew_cards_daily_limit = 15 # a few\n\n# order\n[queue]\nreview_order = \"due\"\n",
    );
    set_item(
        &mut d,
        &["new_cards_daily_limit".into()],
        Some(parse_value("25").unwrap()),
    );
    set_item(
        &mut d,
        &["queue".into(), "review_order".into()],
        Some(parse_value("\"random\"").unwrap()),
    );
    assert_eq!(
        d.to_string(),
        "# My settings\nnew_cards_daily_limit = 25 # a few\n\n# order\n[queue]\nreview_order = \"random\"\n"
    );
}

fn web_values(values: &[(&[&str], serde_json::Value)]) -> UpdateSettingsRequest {
    UpdateSettingsRequest {
        values: values
            .iter()
            .map(|(key, value)| SettingValue {
                key: key.iter().map(ToString::to_string).collect(),
                value: Some(value.clone()),
                toml: None,
            })
            .collect(),
    }
}

async fn event_count(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM event")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The web app's preferences go under `[web]`, whatever their path, without an undo event, and a
/// removed one takes the tables it leaves empty with it.
#[sqlx::test]
async fn web_preferences_are_written_unlogged_under_web(pool: SqlitePool) {
    in_collection(&pool, Some(FILE), Some(SETTINGS), |collection| async move {
        let pool = collection.db.clone();
        let events = event_count(&pool).await;
        let response = update_web_settings(
            &pool,
            web_values(&[
                (&["editor", "font_size"], serde_json::json!(14)),
                (
                    &["editor", "vim_keybindings", "fine"],
                    serde_json::json!(true),
                ),
                (&["show_review_timer"], serde_json::json!(false)),
                (&["queue", "review_order"], serde_json::json!("random")),
            ]),
        )
        .await
        .unwrap();
        assert_eq!(response.event_id, None);
        assert_eq!(event_count(&pool).await, events, "not logged");
        let config = read_external_config().unwrap();
        assert_eq!(
            serde_json::Value::Object(config.web),
            serde_json::json!({
                "editor": { "font_size": 14, "vim_keybindings": { "fine": true } },
                "show_review_timer": false,
                "queue": { "review_order": "random" },
            })
        );
        assert_eq!(
            serde_json::to_value(config.queue.review_order).unwrap(),
            "retrievability",
            "only [web] is written"
        );
        assert!(
            response.settings.text.starts_with("# My settings\n"),
            "comments kept"
        );

        update_web_settings(
            &pool,
            web_values(&[
                (&["editor", "font_size"], serde_json::Value::Null),
                (
                    &["editor", "vim_keybindings", "fine"],
                    serde_json::Value::Null,
                ),
            ]),
        )
        .await
        .unwrap();
        let web = read_external_config().unwrap().web;
        assert!(!web.contains_key("editor"), "{web:?}");

        for key in [&[][..], &[""], &["editor", ""]] {
            let error = update_web_settings(&pool, web_values(&[(key, serde_json::json!(1))]))
                .await
                .unwrap_err();
            assert!(error.to_string().contains("empty"), "{error}");
        }
    })
    .await;
}

/// Undoing a change of other settings leaves the preferences written since alone.
#[sqlx::test]
async fn undo_leaves_web_preferences_alone(pool: SqlitePool) {
    in_collection(&pool, Some(FILE), Some(SETTINGS), |collection| async move {
        let pool = collection.db.clone();
        let change = set_values(
            &pool,
            &[(vec!["new_cards_daily_limit".into()], Some("25".into()))],
        )
        .await
        .unwrap();
        update_web_settings(
            &pool,
            web_values(&[(&["read_aloud"], serde_json::json!(false))]),
        )
        .await
        .unwrap();
        undo_event(
            &pool,
            UndoEventRequest {
                event_id: change.event_id,
                undo_group: false,
            },
        )
        .await
        .unwrap();
        let config = read_external_config().unwrap();
        assert_eq!(config.new_cards_daily_limit, 15);
        assert_eq!(
            config.web.get("read_aloud"),
            Some(&serde_json::json!(false))
        );
    })
    .await;
}

/// The TOML editor's save from an older text keeps what changed since, and refuses only when a
/// key it changes was changed differently since.
#[sqlx::test]
async fn replacing_from_an_older_text_merges(pool: SqlitePool) {
    in_collection(&pool, Some(FILE), Some(SETTINGS), |collection| async move {
        let pool = collection.db.clone();
        update_web_settings(
            &pool,
            web_values(&[(&["read_aloud"], serde_json::json!(false))]),
        )
        .await
        .unwrap();
        let edited = SETTINGS.replace("15 # a few a day", "25 # a few a day");
        let response = replace_settings(
            &pool,
            ReplaceSettingsRequest {
                text: edited.clone(),
                base: Some(SETTINGS.to_string()),
            },
        )
        .await
        .unwrap();
        assert_eq!(response.changed_keys, ["new_cards_daily_limit"]);
        let config = read_external_config().unwrap();
        assert_eq!(config.new_cards_daily_limit, 25);
        assert_eq!(
            config.web.get("read_aloud"),
            Some(&serde_json::json!(false))
        );
        assert!(response.settings.text.contains("25 # a few a day"));

        // Changed differently since: nothing changes
        let other = SETTINGS.replace("15 # a few a day", "30");
        let current = response.settings.text.clone();
        let error = replace_settings(
            &pool,
            ReplaceSettingsRequest {
                text: other,
                base: Some(SETTINGS.to_string()),
            },
        )
        .await
        .unwrap_err();
        match error {
            ReplaceError::ChangedSince(text) => assert_eq!(text, current),
            ReplaceError::Other(e) => panic!("{e}"),
        }
        assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 25);
    })
    .await;
}

/// A sync's merge takes each side's change of a web preference, down to the pointer kind.
#[test]
fn a_merge_takes_each_sides_web_preferences() {
    let base = "[web.editor]\nvim_keybindings = { fine = false, coarse = false }\nfont_size = 13\n";
    let local = "[web.editor]\nvim_keybindings = { fine = true, coarse = false }\nfont_size = 14\n";
    let remote =
        "[web.editor]\nvim_keybindings = { fine = false, coarse = true }\nfont_size = 16\n";
    let (merged, conflicts) = merge3(base, local, remote, Prefer::Remote).unwrap();
    assert_eq!(conflicts, ["web.editor.font_size"]);
    assert_eq!(
        merged,
        "[web.editor]\nvim_keybindings = { fine = true, coarse = true }\nfont_size = 16\n"
    );
}

/// When a newer version of spares has synced an unknown key into `collection_settings` (such as
/// per-preset `fsrs_parameters`), a v1.0 replica can still update `[web]` preferences and other
/// known settings without dropping the newer key, while new typos remain rejected.
#[sqlx::test]
async fn edits_preserve_preexisting_future_settings_and_reject_new_typos(pool: SqlitePool) {
    let future_settings = indoc::indoc! {r#"
        new_cards_daily_limit = 15

        [queue.presets.math]
        query = "tag=math"
        fsrs_parameters = [0.4, 0.6]
    "#};
    in_collection(
        &pool,
        Some(FILE),
        Some(future_settings),
        |collection| async move {
            let pool = collection.db.clone();
            let response = update_web_settings(
                &pool,
                web_values(&[(&["show_review_timer"], serde_json::json!(false))]),
            )
            .await
            .unwrap();
            assert!(
                response
                    .settings
                    .text
                    .contains("fsrs_parameters = [0.4, 0.6]"),
                "pre-existing v1.1+ key must survive v1.0 edits: {}",
                response.settings.text
            );

            // Setting a known key works too
            let change = set_values(
                &pool,
                &[(vec!["new_cards_daily_limit".into()], Some("30".into()))],
            )
            .await
            .unwrap();
            assert!(change.after.contains("fsrs_parameters = [0.4, 0.6]"));
            assert_eq!(read_external_config().unwrap().new_cards_daily_limit, 30);

            // Adding a brand-new unknown key is still rejected
            let err = set_values(&pool, &[(vec!["brand_new_typo".into()], Some("1".into()))])
                .await
                .unwrap_err();
            assert!(err.to_string().contains("unknown field"), "{err}");

            // 3-way merge of local edit + remote v1.1+ key validates forward-compatibly
            let base = "new_cards_daily_limit = 15\n\n[queue.presets.math]\nquery = \"tag=math\"\n";
            let local =
                "new_cards_daily_limit = 25\n\n[queue.presets.math]\nquery = \"tag=math\"\n";
            let remote = future_settings;
            let (merged, conflicts) = merge3(base, local, remote, Prefer::Local).unwrap();
            assert_eq!(conflicts, Vec::<String>::new());
            assert!(
                crate::config::parse_forward_compatible(&merged, "merged").is_ok(),
                "merged: {merged}"
            );
            assert!(merged.contains("new_cards_daily_limit = 25"));
            assert!(merged.contains("fsrs_parameters = [0.4, 0.6]"));
        },
    )
    .await;
}
