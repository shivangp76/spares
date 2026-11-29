//! Optimizing the scheduler's parameters: saving them to the collection's settings and
//! rescheduling, as one `OptimizeScheduler` event that undo reverts entirely, and
//! `auto_optimize`'s proposals.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Duration;
use chrono::Utc;
use sqlx::SqlitePool;

use crate::api::scheduler::apply_optimize_proposal;
use crate::api::scheduler::auto_optimize;
use crate::api::scheduler::auto_optimize_due;
use crate::api::scheduler::discard_optimize_proposal;
use crate::api::scheduler::dismiss_optimize_suggestion;
use crate::api::scheduler::optimize_scheduler;
use crate::api::scheduler::optimize_status;
use crate::api::scheduler::tests::seed_review_history;
use crate::api::undo::redo_event;
use crate::api::undo::undo_event;
use crate::collection::Collection;
use crate::collection::CollectionPaths;
use crate::config::read_external_config;
use crate::model::CardId;
use crate::model::EventType;
use crate::schema::review::OptimizeRequest;
use crate::schema::undo::RedoEventRequest;
use crate::schema::undo::UndoEventRequest;

/// Runs `test` in a collection of its own, whose `config.toml` is `config` and whose settings
/// start as `settings`.
async fn in_collection<F: Future<Output = ()>>(
    pool: &SqlitePool,
    config: &str,
    settings: &str,
    test: impl FnOnce() -> F,
) {
    let root = tempfile::tempdir().unwrap();
    let paths = CollectionPaths::in_dir(root.path());
    std::fs::create_dir_all(&paths.config).unwrap();
    std::fs::write(paths.config_file(), config).unwrap();
    let collection = Arc::new(Collection::new("optimize", pool.clone(), paths));
    collection.set_replica(Some(crate::config::Replica::ROOT));
    collection
        .scope(async {
            set_settings(pool, settings).await;
            Box::pin(test()).await;
        })
        .await;
    drop(root);
}

/// Sets the collection's settings to `text`, as by hand, without logging the change.
async fn set_settings(pool: &SqlitePool, text: &str) {
    let text = text.parse().unwrap();
    crate::settings::edit(pool, false, |doc| {
        *doc = text;
        Ok(())
    })
    .await
    .unwrap();
}

/// Each card's due date and stability.
async fn schedules(pool: &SqlitePool) -> HashMap<CardId, (i64, f64)> {
    sqlx::query_as::<_, (CardId, i64, f64)>("SELECT id, due, stability FROM card")
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|(id, due, stability)| (id, (due, stability)))
        .collect()
}

/// Asserts that `actual` and `expected` have the same due dates and stabilities, to within the
/// last digits of a float: a redo recomputes them, and the platform's math library (Linux's, not
/// macOS's) can round the result of the same computation differently.
fn assert_same_schedules(
    actual: &HashMap<CardId, (i64, f64)>,
    expected: &HashMap<CardId, (i64, f64)>,
) {
    assert_eq!(actual.len(), expected.len(), "the same cards");
    for (id, (due, stability)) in expected {
        let (actual_due, actual_stability) = actual[id];
        assert_eq!(actual_due, *due, "card {id:?}'s due date");
        assert!(
            (actual_stability - stability).abs() <= 1e-9 * stability.abs().max(1.0),
            "card {id:?}'s stability: {actual_stability} against {stability}"
        );
    }
}

const HAND_SET: &str = "# My settings\nload_balance = true\nfsrs_parameters = [0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542]\n";

#[sqlx::test]
async fn undoing_an_optimize_restores_the_parameters_and_the_cards(pool: SqlitePool) {
    in_collection(&pool, "", HAND_SET, || async {
        seed_review_history(&pool, 40, Utc::now() - Duration::days(60)).await;
        let hand_set = read_external_config().unwrap().fsrs_parameters;
        let before = schedules(&pool).await;

        let response =
            optimize_scheduler(&pool, "fsrs", OptimizeRequest { apply: true }, Utc::now())
                .await
                .unwrap();
        assert!(response.applied, "{response:?}");
        let event_id = response.event_id.expect("an OptimizeScheduler event");
        let kind: EventType = sqlx::query_scalar("SELECT kind FROM event WHERE id = ?")
            .bind(event_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kind, EventType::OptimizeScheduler);
        let config = read_external_config().unwrap();
        assert_eq!(config.fsrs_parameters, response.optimized_parameters);
        assert!(config.fsrs_parameters_fitted_at.is_some());
        assert_eq!(
            config.fsrs_parameters_review_count,
            Some(response.review_count)
        );
        let optimized = schedules(&pool).await;
        assert_ne!(optimized, before, "the reschedule moved cards");

        // Not automatic, so a plain undo reaches it
        undo_event(
            &pool,
            UndoEventRequest {
                event_id: None,
                undo_group: false,
            },
        )
        .await
        .unwrap()
        .expect("undone");
        let config = read_external_config().unwrap();
        assert_eq!(
            config.fsrs_parameters, hand_set,
            "the hand-set parameters are back"
        );
        assert_eq!(
            config.fsrs_parameters_fitted_at, None,
            "and count as never optimized"
        );
        assert_eq!(config.fsrs_parameters_review_count, None);
        assert_eq!(schedules(&pool).await, before);
        let settings = crate::settings::cached().unwrap();
        assert!(
            settings.contains("# My settings"),
            "the rest of the settings is kept: {settings}"
        );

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
        let config = read_external_config().unwrap();
        assert_eq!(config.fsrs_parameters, response.optimized_parameters);
        assert_eq!(
            config.fsrs_parameters_review_count,
            Some(response.review_count)
        );
        assert_same_schedules(&schedules(&pool).await, &optimized);
    })
    .await;
}

#[sqlx::test]
async fn an_optimize_is_not_undone_over_parameters_changed_since(pool: SqlitePool) {
    in_collection(&pool, "", "", || async {
        seed_review_history(&pool, 40, Utc::now() - Duration::days(60)).await;
        let response =
            optimize_scheduler(&pool, "fsrs", OptimizeRequest { apply: true }, Utc::now())
                .await
                .unwrap();
        // Set by hand afterwards
        set_settings(&pool, HAND_SET).await;
        let error = undo_event(
            &pool,
            UndoEventRequest {
                event_id: response.event_id,
                undo_group: false,
            },
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("changed since"), "{error}");
        assert_eq!(
            crate::settings::cached().as_deref(),
            Some(HAND_SET),
            "left alone"
        );
    })
    .await;
}

#[sqlx::test]
async fn status_counts_the_reviews_since_the_parameters_were_fitted(pool: SqlitePool) {
    in_collection(&pool, "", HAND_SET, || async {
        seed_review_history(&pool, 120, Utc::now() - Duration::days(60)).await;
        let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
        assert!(status.optimizable);
        assert_eq!(status.review_count, 600);
        assert_eq!(
            status.fitted_at, None,
            "hand-set parameters were never optimized"
        );
        assert_eq!(status.reviews_since, 600);
        assert!(status.suggested, "{status:?}");

        optimize_scheduler(&pool, "fsrs", OptimizeRequest { apply: true }, Utc::now())
            .await
            .unwrap();
        let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
        assert_eq!(status.reviews_since, 0);
        assert_eq!(status.days_since, Some(0));
        assert!(!status.suggested);
        // A month later, with reviews since
        seed_review_history(&pool, 1, Utc::now() - Duration::days(1)).await;
        let status = optimize_status(&pool, "fsrs", Utc::now() + Duration::days(31))
            .await
            .unwrap();
        assert_eq!(status.reviews_since, 5);
        assert!(status.suggested, "{status:?}");
    })
    .await;
}

/// A dismissed suggestion comes back once as many reviews or days have passed since as after
/// optimizing, and holds off `auto_optimize` as long. A fit after it goes by its own date.
#[sqlx::test]
async fn a_dismissed_suggestion_waits_like_a_fit(pool: SqlitePool) {
    in_collection(
        &pool,
        "",
        &format!("auto_optimize = true\n{HAND_SET}"),
        || async {
            seed_review_history(&pool, 120, Utc::now() - Duration::days(60)).await;
            assert!(
                optimize_status(&pool, "fsrs", Utc::now())
                    .await
                    .unwrap()
                    .suggested
            );
            dismiss_optimize_suggestion(&pool, "fsrs", None, Utc::now())
                .await
                .unwrap();
            let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
            assert!(!status.suggested, "{status:?}");
            assert_eq!(
                status.reviews_since, 600,
                "counted from the fit, not the dismissal"
            );
            assert!(!auto_optimize_due(&pool, "fsrs", Utc::now()).await.unwrap());

            // An earlier dismissal, e.g. one a browser kept, doesn't replace it
            let earlier = crate::config::FittedAt {
                date: (Utc::now() - Duration::days(40)).date_naive(),
                review_count: 0,
            };
            dismiss_optimize_suggestion(&pool, "fsrs", Some(earlier), Utc::now())
                .await
                .unwrap();
            assert!(
                !optimize_status(&pool, "fsrs", Utc::now())
                    .await
                    .unwrap()
                    .suggested
            );

            // A month later, with reviews since
            seed_review_history(&pool, 1, Utc::now() - Duration::days(1)).await;
            let later = Utc::now() + Duration::days(31);
            assert!(
                optimize_status(&pool, "fsrs", later)
                    .await
                    .unwrap()
                    .suggested
            );
            assert!(auto_optimize_due(&pool, "fsrs", later).await.unwrap());

            // Optimizing after it goes by its own date
            optimize_scheduler(&pool, "fsrs", OptimizeRequest { apply: true }, later)
                .await
                .unwrap();
            assert!(
                !optimize_status(&pool, "fsrs", later)
                    .await
                    .unwrap()
                    .suggested
            );
        },
    )
    .await;
}

#[sqlx::test]
async fn auto_optimize_proposes_parameters_and_changes_nothing_until_applied(pool: SqlitePool) {
    in_collection(
        &pool,
        "",
        &format!("auto_optimize = true\n{HAND_SET}"),
        || async {
            seed_review_history(&pool, 120, Utc::now() - Duration::days(60)).await;
            let hand_set = read_external_config().unwrap().fsrs_parameters;
            let before = schedules(&pool).await;
            assert!(auto_optimize_due(&pool, "fsrs", Utc::now()).await.unwrap());

            let proposal = auto_optimize(&pool, "fsrs", Utc::now())
                .await
                .unwrap()
                .expect("parameters fitted to a history this forgetful predict it clearly better");
            assert_eq!(
                read_external_config().unwrap().fsrs_parameters,
                hand_set,
                "nothing saved"
            );
            assert_eq!(schedules(&pool).await, before, "nothing moved");
            let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
            assert!(status.auto_optimize);
            assert_eq!(
                status.proposal.as_ref().map(|p| &p.parameters),
                Some(&proposal.parameters)
            );
            assert!(!status.suggested, "the proposal is offered instead");
            assert!(!auto_optimize_due(&pool, "fsrs", Utc::now()).await.unwrap());

            // Discarded, it isn't fitted again until as many reviews or days have passed
            discard_optimize_proposal(&pool).await.unwrap();
            let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
            assert!(status.proposal.is_none());
            assert!(!status.suggested, "{status:?}");
            assert!(!auto_optimize_due(&pool, "fsrs", Utc::now()).await.unwrap());

            // Applied, it is an optimize like any other, and undone with its parameters
            auto_optimize(&pool, "fsrs", Utc::now()).await.unwrap();
            let applied = apply_optimize_proposal(&pool, "fsrs", Utc::now())
                .await
                .unwrap();
            let config = read_external_config().unwrap();
            assert_eq!(config.fsrs_parameters, proposal.parameters);
            assert_eq!(config.fsrs_parameters_review_count, Some(600));
            assert!(
                optimize_status(&pool, "fsrs", Utc::now())
                    .await
                    .unwrap()
                    .proposal
                    .is_none()
            );
            assert!(
                apply_optimize_proposal(&pool, "fsrs", Utc::now())
                    .await
                    .is_err(),
                "applied once"
            );
            undo_event(
                &pool,
                UndoEventRequest {
                    event_id: applied.event_id,
                    undo_group: false,
                },
            )
            .await
            .unwrap();
            assert_eq!(read_external_config().unwrap().fsrs_parameters, hand_set);
            assert_eq!(schedules(&pool).await, before);
        },
    )
    .await;
}

#[sqlx::test]
async fn a_host_with_an_upstream_never_optimizes_by_itself(pool: SqlitePool) {
    let settings = format!("auto_optimize = true\n{HAND_SET}");
    let config = "[sync]\nurl = \"https://example.com\"\n";
    in_collection(&pool, config, &settings, || async {
        seed_review_history(&pool, 120, Utc::now() - Duration::days(60)).await;
        assert!(!auto_optimize_due(&pool, "fsrs", Utc::now()).await.unwrap());
        let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
        assert!(!status.auto_optimize);
        assert!(status.suggested, "it only suggests optimizing");
    })
    .await;
}

#[sqlx::test]
async fn a_proposal_scored_against_parameters_since_replaced_is_dropped(pool: SqlitePool) {
    in_collection(
        &pool,
        "",
        &format!("auto_optimize = true\n{HAND_SET}"),
        || async {
            seed_review_history(&pool, 120, Utc::now() - Duration::days(60)).await;
            auto_optimize(&pool, "fsrs", Utc::now())
                .await
                .unwrap()
                .unwrap();
            set_settings(&pool, "auto_optimize = true\n").await;
            let status = optimize_status(&pool, "fsrs", Utc::now()).await.unwrap();
            assert!(status.proposal.is_none());
            assert!(
                apply_optimize_proposal(&pool, "fsrs", Utc::now())
                    .await
                    .is_err()
            );
        },
    )
    .await;
}
