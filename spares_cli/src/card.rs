use std::fmt::Write;

use miette::Error;
use miette::miette;
use reqwest::Client;
use spares_core::schema::card::CardResponse;
use spares_core::schema::card::CardsSelector;
use spares_core::schema::card::GetLeechesRequest;
use spares_core::schema::card::ScheduleBreakRequest;
use spares_core::schema::card::ScheduleBreakResponse;
use spares_core::schema::card::UnburyRequest;
use spares_core::schema::card::UpdateCardsRequest;
use spares_core::schema::card::UpdateCardsResponse;
use spares_core::schema::note::UpdateTags;
use spares_core::schema::review::OptimizeRequest;
use spares_core::schema::review::OptimizeResponse;
use spares_core::schema::review::ReschedulePreviewResponse;
use spares_core::schema::review::RescheduleResponse;
use spares_core::schema::review::StudyAction;
use spares_core::schema::review::SubmitStudyActionRequest;
use spares_core::schema::statistics::SimulateWorkloadRequest;
use spares_core::schema::statistics::SimulateWorkloadResponse;
use spares_core::search::QueryReturnItemType;

use crate::args::AdvanceArgs;
use crate::args::BreakArgs;
use crate::args::CardArgs;
use crate::args::CardCommands;
use crate::args::ForgetCardArgs;
use crate::args::OptimizeArgs;
use crate::args::PostponeArgs;
use crate::args::RescheduleArgs;
use crate::args::SearchArgs;
use crate::args::SimulateArgs;
use crate::args::SpecialStateLocal;
use crate::args::StepsArgs;
use crate::card_info::fetch_card_reviews;
use crate::card_info::print_card_info;
use crate::history::print_history;
use crate::review::forget_card;
use crate::review::queue::print_queue_positions;
use crate::review::review_cards;
use crate::saved_search::saved_query;
use crate::search::explain_query;
use crate::search::print_examples;
use crate::search::print_fields;
use crate::search::search;
use crate::search::search_cards;
use crate::statistics::print_statistics;
use crate::steps::print_steps_stats;
use crate::utils::confirm_or_fail;
use crate::utils::ensure_ok;
use crate::utils::page_limit_queries;
use crate::utils::with_spinner;
use crate::view::view_cards;

#[expect(clippy::too_many_lines)]
pub(crate) async fn handle(
    card_args: CardArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), Error> {
    match card_args.command {
        CardCommands::Edit {
            selector: selector_local,
            desired_retention,
            special_state: special_state_local,
            due,
            flag,
            tags_to_remove,
            tags_to_add,
            remove_all_tags,
        } => {
            let selector = if let Some(ids) = selector_local.ids {
                CardsSelector::Ids(ids)
            } else if let Some(query) = selector_local.query {
                CardsSelector::Query(query)
            } else {
                unreachable!("by clap conflicts_with")
            };
            let special_state = special_state_local.map(|x| match x {
                SpecialStateLocal::Suspended => {
                    Some(spares_core::schema::card::SpecialStateUpdate::Suspended)
                }
                SpecialStateLocal::Buried => {
                    Some(spares_core::schema::card::SpecialStateUpdate::Buried)
                }
                SpecialStateLocal::None => None,
            });
            let tags = if remove_all_tags {
                UpdateTags::SetTags(tags_to_add.unwrap_or_default())
            } else if tags_to_add.is_some() || tags_to_remove.is_some() {
                UpdateTags::ModifyTags {
                    tags_to_remove,
                    tags_to_add,
                }
            } else {
                UpdateTags::None
            };
            let request = UpdateCardsRequest {
                selector,
                desired_retention,
                special_state,
                due,
                flag,
                tags,
            };
            let url = format!("{}/api/cards", base_url);
            let response = client
                .patch(url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let update_response: UpdateCardsResponse =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::CardJson> = update_response
                .cards
                .into_iter()
                .map(|c| crate::json_output::CardJson::from_response(c, None, base_url))
                .collect();
            crate::json_output::print_json(&items);
        }
        CardCommands::Get {
            id,
            note_id,
            output_format: _,
            json: _,
        } => {
            let url = if let Some(id) = id {
                format!("{}/api/cards/{}", base_url, id)
            } else if let Some(note_id) = note_id {
                format!("{}/api/cards/note_id/{}", base_url, note_id.packed())
            } else {
                unreachable!("by clap required_unless_present")
            };
            let response = client
                .get(&url)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            if id.is_some() {
                let card_response: CardResponse =
                    response.json().await.map_err(|e| miette!("{}", e))?;
                let note = fetch_note_opt(card_response.note_id, base_url, client).await;
                if let Some(n) = note.as_ref() {
                    crate::utils::ensure_cli_parser_variants_for(
                        client,
                        base_url,
                        [n.parser_name.as_str()],
                    )
                    .await;
                }
                crate::json_output::print_json(&crate::json_output::CardJson::from_response(
                    card_response,
                    note.as_ref(),
                    base_url,
                ));
            } else {
                let card_responses: Vec<CardResponse> =
                    response.json().await.map_err(|e| miette!("{}", e))?;
                let note = match note_id {
                    Some(nid) => fetch_note_opt(nid, base_url, client).await,
                    None => None,
                };
                if let Some(n) = note.as_ref() {
                    crate::utils::ensure_cli_parser_variants_for(
                        client,
                        base_url,
                        [n.parser_name.as_str()],
                    )
                    .await;
                }
                let items: Vec<crate::json_output::CardJson> = card_responses
                    .into_iter()
                    .map(|c| {
                        crate::json_output::CardJson::from_response(c, note.as_ref(), base_url)
                    })
                    .collect();
                crate::json_output::print_json(&items);
            }
        }
        CardCommands::List {
            page,
            limit,
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/cards", base_url);
            let response = client
                .get(url)
                .query(&page_limit_queries(page, limit))
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let card_responses: Vec<CardResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::CardJson> = card_responses
                .into_iter()
                .map(|c| crate::json_output::CardJson::from_response(c, None, base_url))
                .collect();
            crate::json_output::print_json(&items);
        }
        CardCommands::Reviews {
            id,
            json,
            output_format,
        } => {
            if json || output_format.is_some() {
                let entries = fetch_card_reviews(id, base_url, client)
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let items: Vec<crate::json_output::CardReviewEntryJson> =
                    entries.into_iter().map(Into::into).collect();
                crate::json_output::print_json(&items);
            } else {
                print_card_info(id, base_url, client)
                    .await
                    .map_err(|e| miette!("{}", e))?;
            }
        }
        CardCommands::History {
            weeks,
            json,
            output_format,
        } => {
            print_history(weeks, json || output_format.is_some(), base_url, client).await?;
        }
        CardCommands::View(view_args) => {
            view_cards(view_args, base_url, client)
                .await
                .map_err(|e| miette!("{}", e))?;
        }
        CardCommands::Search(SearchArgs {
            query,
            output_format,
            json,
            fields: _,
            examples,
            explain,
            saved,
        }) => {
            let output_format = if json {
                crate::args::OutputFormat::Json
            } else {
                output_format
            };
            // Clap requires a query unless `--fields`, `--examples` or `--saved` is given.
            let query = match (query, saved) {
                (Some(query), _) => query,
                (None, Some(name)) => saved_query(&name, base_url, client).await?,
                (None, None) if examples => {
                    print_examples();
                    return Ok(());
                }
                (None, None) => {
                    print_fields();
                    return Ok(());
                }
            };
            if explain {
                print!(
                    "{}",
                    explain_query(query, QueryReturnItemType::Cards, base_url, client).await?
                );
                return Ok(());
            }
            search(
                query,
                QueryReturnItemType::Cards,
                output_format,
                base_url,
                client,
            )
            .await?;
        }
        CardCommands::Review(review_args) => {
            review_cards(review_args, base_url, client)
                .await
                .map_err(|e| miette!("{}", e))?;
        }
        CardCommands::Queue(queue_args) => {
            print_queue_positions(queue_args, base_url, client).await?;
        }
        CardCommands::Advance(AdvanceArgs {
            count,
            scheduler_name,
            query,
        }) => {
            let request = SubmitStudyActionRequest {
                scheduler_name,
                action: StudyAction::Advance { count, query },
                action_id: None,
            };
            let url = format!("{}/api/review/submit", base_url);
            let response = client
                .post(&url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let _ = ensure_ok(response).await?;
            println!("Advanced {} cards.", count);
        }
        CardCommands::Postpone(PostponeArgs {
            count,
            scheduler_name,
            query,
        }) => {
            let request = SubmitStudyActionRequest {
                scheduler_name,
                action: StudyAction::Postpone { count, query },
                action_id: None,
            };
            let url = format!("{}/api/review/submit", base_url);
            let response = client
                .post(&url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let _ = ensure_ok(response).await?;
            println!("Postponed {} cards.", count);
        }
        CardCommands::Break(args) => {
            schedule_break(args, base_url, client).await?;
        }
        CardCommands::Reschedule(RescheduleArgs {
            scheduler_name,
            yes,
        }) => {
            let url = format!("{}/api/scheduler/{}/reschedule", base_url, scheduler_name);
            if !yes {
                let response = client
                    .get(&url)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let preview: ReschedulePreviewResponse = ensure_ok(response)
                    .await?
                    .json()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let prompt = format!(
                    "This recomputes the memory state and due date of every card, including suspended and buried ones.{} Are you sure you want to continue?",
                    moved_cards_note(&preview)
                );
                if !confirm_or_fail(&prompt, "pass --yes to go ahead")? {
                    return Ok(());
                }
            }
            let rescheduled: RescheduleResponse = with_spinner("Rescheduling cards", async {
                let response = client
                    .post(&url)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let response = ensure_ok(response).await?;
                response.json().await.map_err(|e| miette!("{}", e))
            })
            .await?;
            print_rescheduled(rescheduled.event_id);
        }
        CardCommands::Optimize(OptimizeArgs {
            scheduler_name,
            apply,
            yes,
        }) => {
            if apply && !yes {
                let prompt = "If the optimized parameters are better, this saves them to the config and recomputes the memory state and due date of every card. Are you sure you want to continue?";
                if !confirm_or_fail(prompt, "pass --yes to go ahead")? {
                    return Ok(());
                }
            }
            let url = format!("{}/api/scheduler/{}/optimize", base_url, scheduler_name);
            let optimized: OptimizeResponse = with_spinner(
                "Optimizing. This can take a minute on a large collection.",
                async {
                    let response = client
                        .post(&url)
                        .json(&OptimizeRequest { apply })
                        .send()
                        .await
                        .map_err(|e| miette!("{}", e))?;
                    let response = ensure_ok(response).await?;
                    response.json().await.map_err(|e| miette!("{}", e))
                },
            )
            .await?;
            print_optimize_response(&optimized, apply);
        }
        CardCommands::Steps(args @ StepsArgs { .. }) => {
            print_steps_stats(args, base_url, client).await?;
        }
        CardCommands::Forget(ForgetCardArgs { ids, query }) => {
            let card_ids = if let Some(ids_vec) = ids {
                ids_vec
            } else if let Some(q) = query {
                search_cards(q, base_url, client)
                    .await?
                    .into_iter()
                    .map(|(card, _)| card.id)
                    .collect()
            } else {
                unreachable!("--ids or --query is required by clap")
            };
            for card_id in card_ids {
                let forget_response = forget_card(card_id, base_url, client)
                    .await
                    .map_err(|e| miette!("{}", e))?;
                println!(
                    "Forgot card {} (note {}, order {}).",
                    forget_response.card.id,
                    forget_response.card.note_id.letters(),
                    forget_response.card.order
                );
            }
        }
        CardCommands::Unbury { query } => {
            let url = format!("{}/api/cards/unbury", base_url);
            let req = UnburyRequest { query };
            let response = client
                .post(&url)
                .json(&req)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let _ = ensure_ok(response).await?;
            println!("Done");
        }
        CardCommands::Leeches {
            scheduler_name,
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/cards/leeches", base_url);
            let req = GetLeechesRequest { scheduler_name };
            let response = client
                .post(&url)
                .json(&req)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let card_responses: Vec<CardResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::CardJson> = card_responses
                .into_iter()
                .map(|c| crate::json_output::CardJson::from_response(c, None, base_url))
                .collect();
            crate::json_output::print_json(&items);
        }
        CardCommands::Statistics(args) => {
            print_statistics(args, base_url, client).await?;
        }
        CardCommands::Simulate(args) => {
            simulate_workload_cmd(args, base_url, client).await?;
        }
    }
    Ok(())
}

async fn simulate_workload_cmd(
    args: SimulateArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), Error> {
    let url = format!(
        "{}/api/scheduler/{}/simulate",
        base_url, args.scheduler_name
    );
    let req = SimulateWorkloadRequest {
        retentions: args.retention,
        days: args.days,
        preset: args.preset,
        per_preset: args.per_preset,
        new_cards_per_day: args.new_cards_per_day,
        include_plain_fsrs: args.plain_fsrs,
        tz: None,
    };
    let result: SimulateWorkloadResponse = with_spinner("Simulating workload", async {
        let response = client
            .post(&url)
            .json(&req)
            .send()
            .await
            .map_err(|e| miette!("{}", e))?;
        let response = ensure_ok(response).await?;
        response.json().await.map_err(|e| miette!("{}", e))
    })
    .await?;

    if args.json {
        println!("{}", serde_json::to_string_pretty(&result).unwrap());
        return Ok(());
    }

    println!(
        "Simulated {} days ({} existing cards, {} new{}; {} scenarios):",
        result.days,
        result.existing_cards,
        result.existing_new_cards,
        if result.new_cards_per_day > 0 {
            format!(" + {}/day added", result.new_cards_per_day)
        } else {
            String::new()
        },
        result.scenarios.len(),
    );
    println!();
    if args.plain_fsrs {
        println!(
            "{:>10}  {:>11}  {:>9}  {:>9}  {:>11}  {:>12}  {:>11}",
            "Retention",
            "Reviews/day",
            "Min/day",
            "Peak/day",
            "Cards known",
            "Plain rev/d",
            "Plain known",
        );
    } else {
        println!(
            "{:>10}  {:>11}  {:>9}  {:>9}  {:>11}",
            "Retention", "Reviews/day", "Min/day", "Peak/day", "Cards known",
        );
    }
    for s in &result.scenarios {
        if let Some(plain) = &s.plain_fsrs {
            println!(
                "{:>9.0}%  {:>11.1}  {:>9.1}  {:>9}  {:>11.0}  {:>12.1}  {:>11.0}",
                s.desired_retention * 100.0,
                s.avg_reviews_per_day,
                s.avg_minutes_per_day,
                s.peak_reviews_per_day,
                s.cards_known_at_end,
                plain.avg_reviews_per_day,
                plain.cards_known_at_end,
            );
        } else {
            println!(
                "{:>9.0}%  {:>11.1}  {:>9.1}  {:>9}  {:>11.0}",
                s.desired_retention * 100.0,
                s.avg_reviews_per_day,
                s.avg_minutes_per_day,
                s.peak_reviews_per_day,
                s.cards_known_at_end,
            );
        }
        if !s.by_preset.is_empty() {
            for p in &s.by_preset {
                let label = p.preset.as_deref().unwrap_or("(default)");
                println!(
                    "  {:<14}  {:>7.1}/d  {:>6.1}m/d  {:>8.0} known  ({} new)",
                    label,
                    p.avg_reviews_per_day,
                    p.avg_minutes_per_day,
                    p.cards_known_at_end,
                    p.new_cards_introduced,
                );
            }
        }
    }
    Ok(())
}

async fn fetch_note_opt(
    note_id: spares_core::model::NoteId,
    base_url: &str,
    client: &Client,
) -> Option<spares_core::schema::note::NoteResponse> {
    let url = format!("{base_url}/api/notes/{}", note_id.packed());
    let response = client.get(&url).send().await.ok()?;
    let response = ensure_ok(response).await.ok()?;
    response.json().await.ok()
}

/// `spares card break`: prints what the break would do, asks for confirmation, and does it.
async fn schedule_break(args: BreakArgs, base_url: &str, client: &Client) -> Result<(), Error> {
    let BreakArgs {
        from,
        days,
        spread,
        scheduler_name,
        dry_run,
        yes,
    } = args;
    let url = format!("{}/api/cards/break", base_url);
    let send = |dry_run: bool| {
        let request = ScheduleBreakRequest {
            scheduler_name: scheduler_name.clone(),
            start: from,
            days,
            spread,
            dry_run,
        };
        let url = url.clone();
        async move {
            let response = client
                .post(&url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            ensure_ok(response)
                .await?
                .json::<ScheduleBreakResponse>()
                .await
                .map_err(|e| miette!("{}", e))
        }
    };
    let preview = send(true).await?;
    println!("{}", describe_break(&preview, true));
    if dry_run {
        return Ok(());
    }
    if !yes {
        let prompt = format!(
            "Move them, and add {} to {} to the setting `easy_days.specific_dates`?",
            preview.start,
            preview.end.pred_opt().unwrap_or(preview.end)
        );
        if !confirm_or_fail(
            &prompt,
            "pass --yes to go ahead, or --dry-run to only see the moves",
        )? {
            return Ok(());
        }
    }
    let done = send(false).await?;
    // Placement draws at random, so the moves can differ a little from the preview.
    println!("{}", describe_break(&done, false));
    if let Some(id) = done.event_id {
        println!(
            "`spares event undo --event-id {id}` puts the cards back, but leaves the easy days."
        );
    }
    Ok(())
}

/// What a break did, or would do (`preview`).
fn describe_break(response: &ScheduleBreakResponse, preview: bool) -> String {
    let last_day = response.end.pred_opt().unwrap_or(response.end);
    let (verb, cards) = match (preview, response.card_count) {
        (true, 1) => ("would move", "card"),
        (true, _) => ("would move", "cards"),
        (false, 1) => ("moved", "card"),
        (false, _) => ("moved", "cards"),
    };
    let mut out = format!(
        "A break from {} to {} {verb} {} {cards} to the days from {}.",
        response.start, last_day, response.card_count, response.end
    );
    if let Some((day, count)) = response.busiest_day
        && count > 0
    {
        let _ = write!(
            out,
            " The busiest day after it is {day}, with {count} cards due."
        );
    }
    if let Some((before, after)) = response.mean_retrievability {
        let _ = write!(
            out,
            " The moved cards' mean predicted recall falls from {:.1}% to {:.1}%.",
            before * 100.0,
            after * 100.0
        );
    }
    out
}

/// What a reschedule does with the cards moved since their last review, as a sentence after a
/// space, or nothing if there are none.
fn moved_cards_note(preview: &ReschedulePreviewResponse) -> String {
    let count = preview.moved_count;
    if count == 0 {
        return String::new();
    }
    let cards = if count == 1 { "card was" } else { "cards were" };
    if preview.moved_cards_kept {
        format!(
            " {count} {cards} moved since their last review (a due date set by hand, a postponement, an advance or a break) and keep their due date; the setting `reschedule_moved_cards = true` moves them too."
        )
    } else {
        format!(
            " {count} {cards} moved since their last review, and are moved again, since `reschedule_moved_cards` is set."
        )
    }
}

/// Says that every card was rescheduled, and how to undo it.
fn print_rescheduled(event_id: Option<i64>) {
    match event_id {
        // An automatic event: a plain `spares event undo` skips it
        Some(id) => println!(
            "Rescheduled all cards. `spares event undo --event-id {id}` restores their previous schedule."
        ),
        None => println!("Rescheduled all cards. None of them changed."),
    }
}

fn print_optimize_response(response: &OptimizeResponse, apply: bool) {
    println!(
        "Fitted to {} reviews of {} cards. Lower is better:",
        response.review_count, response.card_count
    );
    println!("{:<12}{:>10}{:>10}", "", "Log loss", "RMSE");
    for (name, evaluation) in [
        ("Current", &response.current),
        ("Optimized", &response.optimized),
    ] {
        println!(
            "{:<12}{:>10.4}{:>9.2}%",
            name,
            evaluation.log_loss,
            evaluation.rmse_bins * 100.0
        );
    }
    let parameters = response
        .optimized_parameters
        .iter()
        .map(|parameter| parameter.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    println!("\nfsrs_parameters = [{}]\n", parameters);
    let better = response.optimized.log_loss < response.current.log_loss;
    if response.applied {
        println!("Saved the optimized parameters to the config, and rescheduled all cards.");
        if let Some(id) = response.event_id {
            println!(
                "`spares event undo --event-id {id}` puts back the previous parameters and the cards' schedule."
            );
        }
    } else if !better {
        println!(
            "Kept the current parameters: the optimized ones do not predict your reviews better."
        );
    } else if !apply {
        println!("Run with `--apply` to save them and reschedule every card.");
    }
}
