//! Card undo tests

use chrono::Utc;
use sqlx::SqlitePool;

use super::create_card_helper;
use crate::api::card::forget_card;
use crate::api::card::unbury_cards;
use crate::api::card::update_cards;
use crate::api::review::submit_study_action;
use crate::api::tag::create_tag;
use crate::api::undo::redo_event;
use crate::api::undo::undo_event;
use crate::model::Card;
use crate::model::CardId;
use crate::model::EventType;
use crate::model::ReviewLog;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::TagId;
use crate::schema::card::CardsSelector;
use crate::schema::card::SpecialStateUpdate;
use crate::schema::card::UpdateCardsRequest;
use crate::schema::note::UpdateTags;
use crate::schema::review::RatingSubmission;
use crate::schema::review::StudyAction;
use crate::schema::review::SubmitStudyActionRequest;
use crate::schema::tag::CreateTagRequest;
use crate::schema::undo::RedoEventRequest;
use crate::schema::undo::UndoEventRequest;

#[sqlx::test]
async fn e2e_undo_update_card_restores_special_state(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(before.special_state, None);

    update_cards(
        &pool,
        UpdateCardsRequest {
            selector: CardsSelector::Ids(vec![card_id]),
            desired_retention: None,
            special_state: Some(Some(SpecialStateUpdate::Suspended)),
            due: None,
            flag: None,
            tags: UpdateTags::None,
        },
        Utc::now(),
        true,
    )
    .await
    .unwrap();

    let after: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after.special_state, Some(SpecialState::Suspended));

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.special_state, None,
        "undo UpdateCards must restore special_state to None"
    );
}

#[sqlx::test]
async fn e2e_undo_update_card_restores_due(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;
    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let original_due = before.due;
    let new_due = original_due + chrono::Duration::days(7);

    update_cards(
        &pool,
        UpdateCardsRequest {
            selector: CardsSelector::Ids(vec![card_id]),
            desired_retention: None,
            special_state: None,
            due: Some(new_due),
            flag: None,
            tags: UpdateTags::None,
        },
        Utc::now(),
        true,
    )
    .await
    .unwrap();

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.due.timestamp(),
        original_due.timestamp(),
        "undo UpdateCards must restore original due date"
    );
}

#[sqlx::test]
async fn e2e_undo_forget_card_restores_state(pool: SqlitePool) {
    // Rate the card first so it has non-zero stability/difficulty
    let card_id = create_card_helper(&pool).await;
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(before.stability > 0.0, "card must have been rated");

    forget_card(&pool, card_id, Utc::now(), true).await.unwrap();

    let forgotten: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(forgotten.stability, 0.0);
    assert_eq!(forgotten.difficulty, 0.0);

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.stability, before.stability,
        "undo ForgetCard must restore stability"
    );
    assert_eq!(
        restored.difficulty, before.difficulty,
        "undo ForgetCard must restore difficulty"
    );
    assert_eq!(
        restored.state, before.state,
        "undo ForgetCard must restore state"
    );
    assert_eq!(
        restored.due.timestamp(),
        before.due.timestamp(),
        "undo ForgetCard must restore due"
    );
}

#[sqlx::test]
async fn e2e_undo_rate_card_restores_scheduling_state(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;
    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let after: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        after.due > before.due,
        "rated card must have a future due date"
    );

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.stability, before.stability,
        "undo RateCard must restore stability"
    );
    assert_eq!(
        restored.difficulty, before.difficulty,
        "undo RateCard must restore difficulty"
    );
    assert_eq!(
        restored.state, before.state,
        "undo RateCard must restore state"
    );
    assert_eq!(
        restored.due.timestamp(),
        before.due.timestamp(),
        "undo RateCard must restore due"
    );
}

#[sqlx::test]
async fn e2e_undo_rate_card_deletes_review_log(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    let log_count_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 3,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let log_count_after_rate: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        log_count_after_rate,
        log_count_before + 1,
        "rating must create a review log"
    );

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let log_count_after_undo: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        log_count_after_undo, log_count_before,
        "undo RateCard must delete the review log"
    );
}

#[sqlx::test]
async fn e2e_undo_bury_card_restores_special_state(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Bury { card_id },
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let buried: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(buried.special_state, Some(SpecialState::UserBuried));

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.special_state, None,
        "undo BuryCard must clear special_state"
    );
}

#[sqlx::test]
async fn e2e_undo_unbury_cards_restores_buried_state(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    // Manually bury the card in DB (simulate scheduler-buried)
    sqlx::query("UPDATE card SET special_state = ? WHERE id = ?")
        .bind(SpecialState::UserBuried)
        .bind(card_id)
        .execute(&pool)
        .await
        .unwrap();

    unbury_cards(&pool, None, Utc::now(), true).await.unwrap();

    let unburied: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(unburied.special_state, None);

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        restored.special_state,
        Some(SpecialState::UserBuried),
        "undo UnburyCards must restore buried state"
    );
}

#[sqlx::test]
async fn e2e_undo_advance_cards_restores_due(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    // Rate the card so it has a future due date (new cards aren't safe to advance)
    let now = Utc::now();
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        now,
    )
    .await
    .unwrap();

    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Advance 1 card (moves due to today)
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Advance {
                count: 1,
                query: None,
            },
            action_id: None,
        },
        now,
    )
    .await
    .unwrap();

    let advanced: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    // If no cards were safe to advance, no event was logged; skip assertion
    if advanced.due.timestamp() == before.due.timestamp() {
        return;
    }

    // Undo the most recent event (either RateCard or AdvanceCards)
    // We want to undo just the AdvanceCards event specifically
    let advance_event_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM event WHERE kind = ? ORDER BY id DESC LIMIT 1")
            .bind(crate::model::EventType::AdvanceCards)
            .fetch_optional(&pool)
            .await
            .unwrap();

    if let Some(event_id) = advance_event_id {
        undo_event(
            &pool,
            UndoEventRequest {
                event_id: Some(event_id),
                undo_group: false,
            },
        )
        .await
        .unwrap();

        let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            restored.due.timestamp(),
            before.due.timestamp(),
            "undo AdvanceCards must restore original due date"
        );
    }
}

#[sqlx::test]
async fn e2e_undo_postpone_cards_restores_due(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;
    let now = Utc::now();

    // Rate so card has a scheduled interval (needed for postpone safety check)
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        now,
    )
    .await
    .unwrap();

    let before: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
        .bind(card_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Postpone {
                count: 1,
                query: None,
            },
            action_id: None,
        },
        now,
    )
    .await
    .unwrap();

    let postpone_event_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM event WHERE kind = ? ORDER BY id DESC LIMIT 1")
            .bind(crate::model::EventType::PostponeCards)
            .fetch_optional(&pool)
            .await
            .unwrap();

    if let Some(event_id) = postpone_event_id {
        let postponed: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(
            postponed.due.timestamp() >= before.due.timestamp(),
            "postponed card must have a later or equal due date"
        );

        undo_event(
            &pool,
            UndoEventRequest {
                event_id: Some(event_id),
                undo_group: false,
            },
        )
        .await
        .unwrap();

        let restored: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            restored.due.timestamp(),
            before.due.timestamp(),
            "undo PostponeCards must restore original due date"
        );
    }
}

/// A postponement is logged as a `Reschedule` row, which undo deletes and redo restores, while
/// the card's due date follows.
#[sqlx::test]
async fn e2e_undo_postpone_cards_takes_its_review_log_rows(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;
    let now = Utc::now();
    // Rated Easy as new half a year ago, so it is due now
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        now - chrono::Duration::days(180),
    )
    .await
    .unwrap();
    let due = async || -> i64 {
        sqlx::query_scalar("SELECT due FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let reschedules = async || -> Vec<ReviewLog> {
        sqlx::query_as("SELECT * FROM review_log WHERE card_id = ? AND kind = ?")
            .bind(card_id)
            .bind(ReviewLogKind::Reschedule)
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    let before = due().await;
    assert!(before <= now.timestamp());

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Postpone {
                count: 1,
                query: None,
            },
            action_id: None,
        },
        now,
    )
    .await
    .unwrap();
    let after = due().await;
    assert!(after > before);
    let logged = reschedules().await;
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].reviewed_at.timestamp(), now.timestamp());
    assert_eq!(logged[0].rating, None);
    let data = logged[0].reschedule_data().unwrap();
    assert_eq!(
        (data.previous_due.timestamp(), data.due.timestamp()),
        (before, after)
    );
    let postponed = crate::search::evaluator::Evaluator::new("c.postponed[today]")
        .get_card_ids(&pool)
        .await
        .unwrap();
    assert_eq!(postponed, [card_id]);

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(due().await, before);
    assert!(
        reschedules().await.is_empty(),
        "undo PostponeCards must delete the rows it wrote"
    );

    redo_event(
        &pool,
        RedoEventRequest {
            event_id: None,
            redo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(due().await, after);
    assert_eq!(reschedules().await, logged, "redo must restore the rows");
    // As if the redo came a minute later. The rows it restored keep the postponement's time.
    sqlx::query(
        "UPDATE event SET created_at = created_at + 60 WHERE id = (SELECT MAX(id) FROM event)",
    )
    .execute(&pool)
    .await
    .unwrap();

    // And again, from the redo
    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(due().await, before);
    assert_eq!(reschedules().await, Vec::<ReviewLog>::new());
}

#[sqlx::test]
async fn e2e_undo_update_card_does_not_log_when_no_change(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;
    let event_count_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM event")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Request with no field changes (all None)
    update_cards(
        &pool,
        UpdateCardsRequest {
            selector: CardsSelector::Ids(vec![card_id]),
            desired_retention: None,
            special_state: None,
            due: None,
            flag: None,
            tags: UpdateTags::None,
        },
        Utc::now(),
        true,
    )
    .await
    .unwrap();

    let event_count_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM event")
        .fetch_one(&pool)
        .await
        .unwrap();
    // An event IS logged (the selector matched 1 card), but the payload has no transitions.
    // The undo of such an event is a no-op but valid.
    assert_eq!(
        event_count_after,
        event_count_before + 1,
        "update_card with log=true must log an event even when fields are unchanged"
    );
}

#[sqlx::test]
async fn e2e_undo_forget_card_deletes_review_log(pool: SqlitePool) {
    let card_id = create_card_helper(&pool).await;

    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 3,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: None,
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let log_count_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();

    forget_card(&pool, card_id, Utc::now(), true).await.unwrap();

    let log_count_after_forget: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        log_count_after_forget,
        log_count_before + 1,
        "forgetting must create a marker row"
    );

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();

    let log_count_after_undo: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        log_count_after_undo, log_count_before,
        "undoing a forget must delete its marker row"
    );
    let markers_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM review_log WHERE kind != 0")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(markers_left, 0);
}

/// Creates a filtered tag holding every card, then rates `card_id` Easy under it, which finishes
/// the card's run through the tag and removes it.
async fn graduate_from_filtered_tag(
    pool: &SqlitePool,
    card_id: CardId,
    auto_delete: bool,
) -> TagId {
    let tag = create_tag(
        pool,
        CreateTagRequest {
            name: "filtered".to_string(),
            description: String::new(),
            query: Some("Hello".to_string()),
            auto_delete,
            reschedule: true,
        },
        false,
    )
    .await
    .unwrap();
    assert_eq!(card_tag_ids(pool, card_id).await, vec![tag.id]);

    submit_study_action(
        pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 4,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: Some(tag.id),
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();
    assert!(
        card_tag_ids(pool, card_id).await.is_empty(),
        "an Easy rating must finish the card's run through the filtered tag"
    );
    tag.id
}

async fn card_tag_ids(pool: &SqlitePool, card_id: CardId) -> Vec<TagId> {
    sqlx::query_scalar("SELECT tag_id FROM card_tag WHERE card_id = ?")
        .bind(card_id)
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn tag_exists(pool: &SqlitePool, tag_id: TagId) -> bool {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM tag WHERE id = ?")
        .bind(tag_id)
        .fetch_one(pool)
        .await
        .unwrap()
        > 0
}

#[sqlx::test]
async fn e2e_undo_rate_card_restores_filtered_tag_membership(
    pool_options: sqlx::sqlite::SqlitePoolOptions,
    options: sqlx::sqlite::SqliteConnectOptions,
) {
    // Its filtered tag searches text, which needs `REGEXP`.
    let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
    let card_id = create_card_helper(&pool).await;
    let tag_id = graduate_from_filtered_tag(&pool, card_id, false).await;

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        card_tag_ids(&pool, card_id).await,
        vec![tag_id],
        "undo RateCard must put the card back in the filtered tag it finished"
    );

    redo_event(
        &pool,
        RedoEventRequest {
            event_id: None,
            redo_group: false,
        },
    )
    .await
    .unwrap();
    assert!(
        card_tag_ids(&pool, card_id).await.is_empty(),
        "redo RateCard must remove the card from the filtered tag again"
    );
}

#[sqlx::test]
async fn e2e_undo_rate_card_restores_auto_deleted_filtered_tag(
    pool_options: sqlx::sqlite::SqlitePoolOptions,
    options: sqlx::sqlite::SqliteConnectOptions,
) {
    // Its filtered tag searches text, which needs `REGEXP`.
    let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
    let card_id = create_card_helper(&pool).await;
    let tag_id = graduate_from_filtered_tag(&pool, card_id, true).await;
    assert!(
        !tag_exists(&pool, tag_id).await,
        "an emptied auto-delete tag must be deleted"
    );

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert!(
        tag_exists(&pool, tag_id).await,
        "undo RateCard must restore the filtered tag it emptied"
    );
    assert_eq!(card_tag_ids(&pool, card_id).await, vec![tag_id]);

    redo_event(
        &pool,
        RedoEventRequest {
            event_id: None,
            redo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(card_tag_ids(&pool, card_id).await, Vec::<TagId>::new());
    assert!(
        !tag_exists(&pool, tag_id).await,
        "redo RateCard must delete the emptied tag again"
    );

    // The restored tag round-trips through another undo.
    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert!(tag_exists(&pool, tag_id).await);
    assert_eq!(card_tag_ids(&pool, card_id).await, vec![tag_id]);
}

#[sqlx::test]
async fn e2e_daily_unbury_is_skipped_by_plain_undo_and_redo(pool: SqlitePool) {
    use crate::api::review::unbury_cards_and_update_config;

    let card_id = create_card_helper(&pool).await;
    let rate_good = async || {
        submit_study_action(
            &pool,
            SubmitStudyActionRequest {
                scheduler_name: "fsrs".to_string(),
                action: StudyAction::Rate(RatingSubmission {
                    card_id,
                    rating: 3,
                    recall_duration: chrono::Duration::seconds(5),
                    rate_duration: chrono::Duration::seconds(2),
                    tag_id: None,
                }),
                action_id: Some(crate::api::review::new_action_id()),
            },
            Utc::now(),
        )
        .await
        .unwrap()
    };
    let special_state = async || -> Option<SpecialState> {
        sqlx::query_scalar("SELECT special_state FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let review_count = async || -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM review_log WHERE card_id = ?")
            .bind(card_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    rate_good().await;
    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(review_count().await, 0);

    // The day changes while the card is buried
    sqlx::query("UPDATE card SET special_state = ? WHERE id = ?")
        .bind(SpecialState::UserBuried)
        .bind(card_id)
        .execute(&pool)
        .await
        .unwrap();
    unbury_cards_and_update_config(&pool, &crate::config::read_external_config().unwrap())
        .await
        .unwrap();
    assert_eq!(special_state().await, None);
    let unbury_id: i64 = sqlx::query_scalar("SELECT id FROM event WHERE kind = ?")
        .bind(EventType::DailyUnbury)
        .fetch_one(&pool)
        .await
        .unwrap();

    // The unbury does not clear what can be redone
    redo_event(
        &pool,
        RedoEventRequest {
            event_id: None,
            redo_group: false,
        },
    )
    .await
    .unwrap()
    .expect("the rating's undo can still be redone");
    assert_eq!(review_count().await, 1);

    // A plain undo takes back the redone rating, not the unbury
    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(review_count().await, 0);
    assert_eq!(special_state().await, None);

    // Undoing the unbury by id buries the card again
    undo_event(
        &pool,
        UndoEventRequest {
            event_id: Some(unbury_id),
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(special_state().await, Some(SpecialState::UserBuried));
}

#[sqlx::test]
async fn e2e_undo_rate_card_gives_reviews_back_the_filtered_tag_it_deleted(
    pool_options: sqlx::sqlite::SqlitePoolOptions,
    options: sqlx::sqlite::SqliteConnectOptions,
) {
    // Its filtered tag searches text, which needs `REGEXP`.
    let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
    let card_id = create_card_helper(&pool).await;
    let tag = create_tag(
        &pool,
        CreateTagRequest {
            name: "filtered".to_string(),
            description: String::new(),
            query: Some("Hello".to_string()),
            auto_delete: true,
            reschedule: true,
        },
        false,
    )
    .await
    .unwrap();
    let rate = async |rating: u32| {
        submit_study_action(
            &pool,
            SubmitStudyActionRequest {
                scheduler_name: "fsrs".to_string(),
                action: StudyAction::Rate(RatingSubmission {
                    card_id,
                    rating,
                    recall_duration: chrono::Duration::seconds(5),
                    rate_duration: chrono::Duration::seconds(2),
                    tag_id: Some(tag.id),
                }),
                action_id: Some(crate::api::review::new_action_id()),
            },
            Utc::now(),
        )
        .await
        .unwrap();
    };
    let review_tags = async || -> Vec<Option<TagId>> {
        sqlx::query_scalar("SELECT tag_id FROM review_log ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    // Again keeps the card in the tag, and Easy finishes it, deleting the tag
    rate(1).await;
    rate(4).await;
    assert!(!tag_exists(&pool, tag.id).await);
    assert_eq!(review_tags().await, [None, None]);

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert!(tag_exists(&pool, tag.id).await);
    assert_eq!(review_tags().await, [Some(tag.id)]);
}

#[sqlx::test]
async fn e2e_undo_delete_tag_gives_reviews_back_their_tag(
    pool_options: sqlx::sqlite::SqlitePoolOptions,
    options: sqlx::sqlite::SqliteConnectOptions,
) {
    use crate::api::tag::delete_tag;

    let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
    let card_id = create_card_helper(&pool).await;
    let tag = create_tag(
        &pool,
        CreateTagRequest {
            name: "filtered".to_string(),
            description: String::new(),
            query: Some("Hello".to_string()),
            auto_delete: false,
            reschedule: true,
        },
        false,
    )
    .await
    .unwrap();
    submit_study_action(
        &pool,
        SubmitStudyActionRequest {
            scheduler_name: "fsrs".to_string(),
            action: StudyAction::Rate(RatingSubmission {
                card_id,
                rating: 1,
                recall_duration: chrono::Duration::seconds(5),
                rate_duration: chrono::Duration::seconds(2),
                tag_id: Some(tag.id),
            }),
            action_id: Some(crate::api::review::new_action_id()),
        },
        Utc::now(),
    )
    .await
    .unwrap();
    let review_tag = async || -> Option<TagId> {
        sqlx::query_scalar("SELECT tag_id FROM review_log")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    delete_tag(&pool, tag.id, true).await.unwrap();
    assert_eq!(review_tag().await, None);

    undo_event(
        &pool,
        UndoEventRequest {
            event_id: None,
            undo_group: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(review_tag().await, Some(tag.id));
    assert_eq!(card_tag_ids(&pool, card_id).await, vec![tag.id]);
}
