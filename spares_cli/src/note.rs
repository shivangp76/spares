use miette::Error;
use miette::IntoDiagnostic;
use miette::miette;
use reqwest::Client;
use serde_json::Map;
use spares_core::model::NoteId;
use spares_core::schema::note::CreateNoteRequest;
use spares_core::schema::note::CreateNotesRequest;
use spares_core::schema::note::DeleteNotesRequest;
use spares_core::schema::note::ExportNotesRequest;
use spares_core::schema::note::ExportNotesResponse;
use spares_core::schema::note::NoteResponse;
use spares_core::schema::note::NotesResponse;
use spares_core::schema::note::NotesSelector;
use spares_core::schema::note::RenderNotesRequest;
use spares_core::schema::note::UpdateNotesRequest;
use spares_core::schema::note::UpdateNotesResponse;
use spares_core::schema::note::UpdateTags;
use spares_core::search::QueryReturnItemType;

use crate::args::GenerateArgs;
use crate::args::NoteArgs;
use crate::args::NoteCommands;
use crate::args::SearchArgs;
use crate::graph::chart;
use crate::saved_search::saved_query;
use crate::search::explain_query;
use crate::search::print_examples;
use crate::search::print_fields;
use crate::search::search;
use crate::search::search_note_responses;
use crate::utils::confirm_or_fail;
use crate::utils::ensure_ok;
use crate::utils::page_limit_queries;
use crate::utils::parse_custom_data;
use crate::utils::parse_list;
use crate::utils::with_spinner;
use crate::view::view_notes;

#[expect(clippy::too_many_lines)]
pub(crate) async fn handle(
    note_args: NoteArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), Error> {
    match note_args.command {
        NoteCommands::Add {
            data,
            parser_id,
            keywords,
            tags,
            is_suspended,
            custom_data,
        } => {
            let custom_data = match custom_data {
                Some(s) => parse_custom_data(&s)?,
                None => Map::new(),
            };
            let create_note_request = CreateNoteRequest {
                data,
                keywords: parse_list(keywords.as_str()),
                tags,
                is_suspended,
                custom_data,
            };
            let request = CreateNotesRequest {
                parser_id,
                requests: vec![create_note_request],
            };
            let url = format!("{}/api/notes", base_url);
            let response = client
                .post(url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: NotesResponse = response.json().await.map_err(|e| miette!("{}", e))?;
            crate::utils::ensure_cli_parser_variants_for(
                client,
                base_url,
                response.notes.iter().map(|n| n.parser_name.as_str()),
            )
            .await;
            let notes: Vec<crate::json_output::NoteJson> = response
                .notes
                .into_iter()
                .map(|n| crate::json_output::NoteJson::from_response(n, base_url))
                .collect();
            crate::json_output::print_json(&crate::json_output::NotesCreatedJson {
                notes,
                event_id: response.event_id,
            });
        }
        NoteCommands::Edit {
            selector,
            data,
            parser_id,
            keywords,
            tags_to_remove,
            tags_to_add,
            remove_all_tags,
            custom_data,
        } => {
            let selector = selector
                .get_notes_selector()
                .map_err(|e| miette!("{}", e))?;
            // A live note's data comes from its source file, which the next `spares import` of it
            // would restore. Its tags and keywords stay editable, as on the web.
            if data.is_some() || parser_id.is_some() || custom_data.is_some() {
                let live = live_notes(&selector, base_url, client).await?;
                if !live.is_empty() {
                    return Err(miette!(
                        "Only the tags and keywords of a live note can be edited here: {}. Edit \
                         the note in its source file and run `spares import` instead.",
                        live.iter()
                            .map(|(id, lsn)| format!("note {id} is live (live-sync-name `{lsn}`)"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
            let tags = if remove_all_tags {
                // If `tags_to_add` is empty, this will just set all tags to nothing which will remove all tags. Otherwise, it will remove all tags and then add `tags_to_add`
                UpdateTags::SetTags(tags_to_add.unwrap_or_default())
            } else {
                UpdateTags::ModifyTags {
                    tags_to_remove,
                    tags_to_add,
                }
            };
            let custom_data = match custom_data {
                Some(s) => Some(parse_custom_data(&s)?),
                None => None,
            };
            let request = UpdateNotesRequest {
                selector,
                data,
                parser_id,
                keywords: keywords.as_deref().map(parse_list),
                tags,
                custom_data,
            };
            let url = format!("{}/api/notes", base_url);
            let response = client
                .patch(&url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let update_response: UpdateNotesResponse =
                response.json().await.map_err(|e| miette!("{}", e))?;
            crate::utils::ensure_cli_parser_variants_for(
                client,
                base_url,
                update_response.notes.iter().map(|n| n.parser_name.as_str()),
            )
            .await;
            let items: Vec<crate::json_output::NoteJson> = update_response
                .notes
                .into_iter()
                .map(|n| crate::json_output::NoteJson::from_response(n, base_url))
                .collect();
            crate::json_output::print_json(&items);
        }
        NoteCommands::Delete { selector } => {
            let selector = selector
                .get_notes_selector()
                .map_err(|e| miette!("{}", e))?;
            let request = DeleteNotesRequest { selector };
            let url = format!("{}/api/notes", base_url);
            let response = client
                .delete(url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let _ = ensure_ok(response).await?;
            println!("Done");
        }
        NoteCommands::Get {
            id,
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/notes/{}", base_url, id.packed());
            let response = client
                .get(&url)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let note_response: NoteResponse =
                response.json().await.map_err(|e| miette!("{}", e))?;
            crate::utils::ensure_cli_parser_variants_for(
                client,
                base_url,
                [note_response.parser_name.as_str()],
            )
            .await;
            crate::json_output::print_json(&crate::json_output::NoteJson::from_response(
                note_response,
                base_url,
            ));
        }
        NoteCommands::List {
            page,
            limit,
            graph,
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/notes", base_url);
            let response = client
                .get(url)
                .query(&page_limit_queries(page, limit))
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let note_responses: Vec<NoteResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            if graph {
                chart(note_responses);
            } else {
                crate::utils::ensure_cli_parser_variants_for(
                    client,
                    base_url,
                    note_responses.iter().map(|n| n.parser_name.as_str()),
                )
                .await;
                let items: Vec<crate::json_output::NoteJson> = note_responses
                    .into_iter()
                    .map(|n| crate::json_output::NoteJson::from_response(n, base_url))
                    .collect();
                crate::json_output::print_json(&items);
            }
        }
        NoteCommands::View(view_args) => {
            view_notes(view_args, base_url, client)
                .await
                .map_err(|e| miette!("{}", e))?;
        }
        NoteCommands::Search(SearchArgs {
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
                    explain_query(query, QueryReturnItemType::Notes, base_url, client).await?
                );
                return Ok(());
            }
            search(
                query,
                QueryReturnItemType::Notes,
                output_format,
                base_url,
                client,
            )
            .await?;
        }
        NoteCommands::Export(export_args) if export_args.format.is_some() => {
            use spares_core::api::note::export_cards::CardExportFormat;
            use spares_core::api::note::export_cards::ExportCardsRequest;
            use spares_core::api::note::export_cards::ExportCardsResponse;
            let request = ExportCardsRequest {
                query: export_args.query,
                format: if export_args.format.as_deref() == Some("apkg") {
                    CardExportFormat::Apkg
                } else {
                    CardExportFormat::Csv
                },
                with_history: export_args.with_history,
            };
            let url = format!("{}/api/notes/export/cards", base_url);
            let result: ExportCardsResponse = with_spinner("Exporting cards", async {
                let response = client
                    .post(url)
                    .json(&request)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let response = ensure_ok(response).await?;
                response.json().await.map_err(|e| miette!("{}", e))
            })
            .await?;
            let bytes = result.bytes().map_err(|e| miette!("{e}"))?;
            tokio::fs::write(&export_args.output_dir, bytes)
                .await
                .into_diagnostic()?;
            println!(
                "Wrote {} with {} card(s) of {} note(s).",
                export_args.output_dir.display(),
                result.card_count,
                result.note_count
            );
            if result.links_left_out > 0 {
                println!(
                    "{} link(s) left out: links between notes only work in spares, so they stay as text.",
                    result.links_left_out
                );
            }
            if result.cards_left_out > 0 {
                println!(
                    "{} card(s) left out: their clozes are all image occlusions, which the file can't hold.",
                    result.cards_left_out
                );
            }
        }
        NoteCommands::Export(export_args) => {
            let request = ExportNotesRequest {
                query: export_args.query,
                share: export_args.share,
            };
            let url = format!("{}/api/notes/export", base_url);
            let result: ExportNotesResponse = with_spinner("Exporting notes", async {
                let response = client
                    .post(url)
                    .json(&request)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let response = ensure_ok(response).await?;
                response.json().await.map_err(|e| miette!("{}", e))
            })
            .await?;
            if result.private_notes_left_out > 0 {
                println!("Left out {} private notes", result.private_notes_left_out);
            }
            for path in &result.missing_media {
                println!("No file at {path}, so the notes still name it");
            }
            if export_args.zip {
                let zip = spares_core::api::note::share_bundle::write_bundle(&result)
                    .map_err(|e| miette!("{e}"))?;
                tokio::fs::write(&export_args.output_dir, zip)
                    .await
                    .into_diagnostic()?;
                println!(
                    "Wrote {} with {} files of notes and {} images, audio clips and image \
                     occlusion files",
                    export_args.output_dir.display(),
                    result.files.len(),
                    result.media.len()
                );
                return Ok(());
            }
            tokio::fs::create_dir_all(&export_args.output_dir)
                .await
                .into_diagnostic()?;
            for (extension, content) in &result.files {
                if extension.is_empty()
                    || extension.starts_with('.')
                    || extension.contains("..")
                    || !extension
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                {
                    return Err(miette!("Refusing unsafe export extension: {extension}"));
                }
                let filename = format!("export.{}", extension);
                let path = export_args.output_dir.join(&filename);
                tokio::fs::write(&path, content).await.into_diagnostic()?;
                println!("Wrote {}", filename);
            }
            for media in &result.media {
                if media.name.is_empty()
                    || media.name.starts_with('.')
                    || !media
                        .name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    return Err(miette!(
                        "Refusing unsafe exported media name: {}",
                        media.name
                    ));
                }
                let path = export_args.output_dir.join(media.relative_path());
                if let Some(dir) = path.parent() {
                    tokio::fs::create_dir_all(dir).await.into_diagnostic()?;
                }
                tokio::fs::write(&path, &media.contents)
                    .await
                    .into_diagnostic()?;
            }
            if !result.media.is_empty() {
                println!(
                    "Wrote {} images, audio clips and image occlusion files into {}",
                    result.media.len(),
                    spares_core::api::note::shared_media::SHARED_MEDIA_DIR
                );
            }
        }
        NoteCommands::Generate(GenerateArgs {
            query,
            overridden_output_raw_dir,
            include_linked_notes,
            include_cards,
            render,
            force_render,
            yes,
        }) => {
            // With a notes repository, files are written to spares' copy, never over your edits.
            let local_vcs_enabled = crate::local::is_local_host(base_url)
                && spares_core::collection::current().is_some()
                && spares_core::notes_vcs::enabled();
            if !local_vcs_enabled && !yes {
                let prompt = "Note that this will overwrite any unsaved changes you have. Please sync your notes before proceeding. Are you sure you want to continue?";
                if !confirm_or_fail(prompt, "pass --yes to go ahead")? {
                    return Ok(());
                }
            }
            let request = RenderNotesRequest {
                selector: query.map_or(NotesSelector::All, NotesSelector::Query),
                immutable_note_ids: None,
                overridden_output_raw_dir,
                include_linked_notes,
                include_cards,
                generate_rendered: render,
                force_generate_rendered: force_render,
            };
            let url = format!("{}/api/notes/generate_files", base_url);
            let message = if render || force_render {
                "Generating and rendering note files"
            } else {
                "Generating note files"
            };
            with_spinner(message, async {
                let response = client
                    .post(url)
                    .json(&request)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                ensure_ok(response).await
            })
            .await?;
            println!("Done");
        }
    }
    Ok(())
}

/// The live notes among those `selector` selects, with their `live_sync_name`.
async fn live_notes(
    selector: &NotesSelector,
    base_url: &str,
    client: &Client,
) -> Result<Vec<(NoteId, String)>, Error> {
    let notes = match selector {
        NotesSelector::Ids(ids) => {
            let mut notes = Vec::with_capacity(ids.len());
            for id in ids {
                let url = format!("{}/api/notes/{}", base_url, id.packed());
                let response = client
                    .get(&url)
                    .send()
                    .await
                    .map_err(|e| miette!("{}", e))?;
                let response = ensure_ok(response).await?;
                let note: NoteResponse = response.json().await.map_err(|e| miette!("{}", e))?;
                notes.push(note);
            }
            notes
        }
        NotesSelector::Query(query) => {
            search_note_responses(query.clone(), base_url, client).await?
        }
        NotesSelector::All => unreachable!("`NotesSelectorLocal` never selects all notes"),
    };
    Ok(notes
        .into_iter()
        .filter_map(|note| {
            let lsn = note
                .custom_data
                .get("live_sync_name")?
                .as_str()?
                .to_string();
            Some((note.id, lsn))
        })
        .collect())
}
