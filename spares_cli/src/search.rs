use std::path::Path;

use miette::Error;
use miette::miette;
use reqwest::Client;
use spares_core::parsers::RenderOutputDirectoryType;
use spares_core::parsers::generate_files::CardSide;
use spares_core::parsers::generate_files::RenderOutputType;
use spares_core::parsers::get_output_raw_dir;
use spares_core::schema::card::CardResponse;
use spares_core::schema::note::NoteResponse;
use spares_core::schema::note::SearchNotesRequest;
use spares_core::schema::note::SearchNotesResponse;
use spares_core::search::FieldInfo;
use spares_core::search::QueryReturnItemType;

use crate::args::OutputFormat;
use crate::utils::compute_note_raw_path;
use crate::utils::compute_note_rendered_path;
use crate::utils::ensure_ok;

/// Prints the fields a query can use, one per line, in aligned columns.
pub(crate) fn print_fields() {
    let fields = spares_core::search::fields();
    let width = |column: fn(&FieldInfo) -> &str| {
        fields
            .iter()
            .map(|field| column(field).chars().count())
            .max()
            .unwrap_or(0)
    };
    let (name_width, kind_width, example_width) = (
        width(|field| field.name),
        width(|field| field.kind),
        width(|field| field.example),
    );
    for field in &fields {
        println!(
            "{:name_width$}  {:kind_width$}  {:example_width$}  {}",
            field.name, field.kind, field.example, field.about
        );
    }
}

/// Prints the example queries, under the heading of each section, with the queries aligned.
pub(crate) fn print_examples() {
    let examples = spares_core::search::examples();
    let width = examples
        .iter()
        .map(|example| example.query.chars().count())
        .max()
        .unwrap_or(0);
    let mut section = "";
    for example in examples {
        if example.section != section {
            if !section.is_empty() {
                println!();
            }
            section = example.section;
            println!("{section}");
        }
        println!("  {:width$}  {}", example.query, example.about);
    }
}

async fn search_notes(
    query: String,
    output_type: QueryReturnItemType,
    base_url: &str,
    client: &Client,
) -> Result<SearchNotesResponse, Error> {
    let request = SearchNotesRequest { query, output_type };
    let url = format!("{}/api/notes/search", base_url);
    let response = client
        .post(url)
        .json(&request)
        .send()
        .await
        .map_err(|e| miette!("{}", e))?;
    let response = ensure_ok(response).await?;
    response.json().await.map_err(|e| miette!("{}", e))
}

pub(crate) async fn search_note_responses(
    query: String,
    base_url: &str,
    client: &Client,
) -> Result<Vec<NoteResponse>, Error> {
    match search_notes(query, QueryReturnItemType::Notes, base_url, client).await? {
        SearchNotesResponse::Notes(note_responses) => {
            Ok(note_responses.into_iter().map(|(note, _)| note).collect())
        }
        SearchNotesResponse::Cards(_) => {
            unreachable!("search with Notes output type returns notes")
        }
    }
}

pub(crate) async fn search_cards(
    query: String,
    base_url: &str,
    client: &Client,
) -> Result<Vec<(CardResponse, String)>, Error> {
    match search_notes(query, QueryReturnItemType::Cards, base_url, client).await? {
        SearchNotesResponse::Cards(card_responses) => Ok(card_responses),
        SearchNotesResponse::Notes(_) => {
            unreachable!("search with Cards output type returns cards")
        }
    }
}

/// Explains `query` via the server so the SQL reflects the server's collection settings (time
/// zone, day boundary, scheduler weights, etc.).
pub(crate) async fn explain_query(
    query: String,
    item: QueryReturnItemType,
    base_url: &str,
    client: &Client,
) -> Result<String, Error> {
    #[derive(serde::Deserialize)]
    struct ExplainResponse {
        explanation: String,
    }
    let url = format!("{base_url}/api/search/explain");
    let response = client
        .post(url)
        .json(&serde_json::json!({ "query": query, "item": item }))
        .send()
        .await
        .map_err(|e| miette!("{e}"))?;
    let response = ensure_ok(response).await?;
    let body: ExplainResponse = response.json().await.map_err(|e| miette!("{e}"))?;
    Ok(body.explanation)
}

pub(crate) async fn search(
    query: String,
    output_type: QueryReturnItemType,
    output_format: OutputFormat,
    base_url: &str,
    client: &Client,
) -> Result<(), Error> {
    // Another host's files are on its machine, not in this one's collection: its rendered files
    // are given by their URL, and its raw files can't be given
    let local = crate::local::is_local_host(base_url);
    if !local && output_format == OutputFormat::RawFilepath {
        return Err(miette!(
            "{base_url} is not the host on this machine, so its notes' raw files are on its own \
             machine. Use `--output-format rendered-filepath` for the URLs of their rendered files."
        ));
    }
    let rendered = |path: &Path| {
        if local {
            path.display().to_string()
        } else {
            crate::local::host_file_url(base_url, path)
        }
    };
    if output_format == OutputFormat::Json {
        match output_type {
            QueryReturnItemType::Notes => {
                let response = search_notes(query, output_type, base_url, client).await?;
                if let SearchNotesResponse::Notes(note_responses) = response {
                    let items: Vec<crate::json_output::NoteJson> = note_responses
                        .into_iter()
                        .map(|(note, _)| {
                            crate::json_output::NoteJson::from_response(note, base_url)
                        })
                        .collect();
                    crate::json_output::print_json(&items);
                }
            }
            QueryReturnItemType::Cards => {
                let items = search_card_matches(&query, base_url, client).await?;
                let json_items: Vec<crate::json_output::CardJson> = items
                    .into_iter()
                    .map(|m| crate::json_output::CardJson::from_match(m, base_url))
                    .collect();
                crate::json_output::print_json(&json_items);
            }
        }
        return Ok(());
    }
    let response = search_notes(query, output_type, base_url, client).await?;
    match response {
        SearchNotesResponse::Notes(note_responses) => {
            for (note_response, parser_name) in note_responses {
                match output_format {
                    OutputFormat::RawFilepath => {
                        match compute_note_raw_path(parser_name.as_str(), note_response.id) {
                            Ok(p) => println!("{}", p.display()),
                            Err(e) => eprintln!("Error: {}", e),
                        }
                    }
                    OutputFormat::RenderedFilepath => {
                        match compute_note_rendered_path(parser_name.as_str(), note_response.id) {
                            Ok(p) => println!("{}", rendered(&p)),
                            Err(e) => eprintln!("Error: {}", e),
                        }
                    }
                    OutputFormat::Json => unreachable!("handled above"),
                }
            }
        }
        SearchNotesResponse::Cards(card_responses) => {
            crate::utils::ensure_cli_parser_variants_for(
                client,
                base_url,
                card_responses.iter().map(|(_, p)| p.as_str()),
            )
            .await;
            for (card_response, parser_name) in card_responses {
                let parser = crate::utils::find_cli_parser(parser_name.as_str())?;
                match output_format {
                    OutputFormat::RawFilepath => {
                        let mut card_raw_path = get_output_raw_dir(
                            parser.get_parser_name(),
                            RenderOutputType::Card(card_response.order as usize, CardSide::Front),
                            None,
                        );
                        card_raw_path.push(parser.get_output_filename(
                            RenderOutputType::Card(card_response.order as usize, CardSide::Front),
                            card_response.note_id,
                        ));
                        card_raw_path.set_extension(parser.file_extension());
                        println!("{}", card_raw_path.display());
                    }
                    OutputFormat::RenderedFilepath => {
                        let mut card_rendered_path =
                            parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
                        card_rendered_path.push(parser.get_output_filename(
                            RenderOutputType::Card(card_response.order as usize, CardSide::Front),
                            card_response.note_id,
                        ));
                        println!("{}", rendered(&card_rendered_path));
                    }
                    OutputFormat::Json => unreachable!("handled above"),
                }
            }
        }
    }
    Ok(())
}

async fn search_card_matches(
    query: &str,
    base_url: &str,
    client: &Client,
) -> Result<Vec<spares_core::schema::note::CardMatch>, Error> {
    use spares_core::schema::note::SearchPageItems;
    use spares_core::schema::note::SearchPageRequest;
    use spares_core::schema::note::SearchPageResponse;

    let url = format!("{base_url}/api/notes/search/page");
    let limit = 1000usize;
    let mut page = 1usize;
    let mut all = Vec::new();
    loop {
        let req = SearchPageRequest {
            query: query.to_string(),
            output_type: QueryReturnItemType::Cards,
            page,
            limit,
            sort: None,
        };
        let response = client
            .post(&url)
            .json(&req)
            .send()
            .await
            .map_err(|e| miette!("{e}"))?;
        let body: SearchPageResponse = ensure_ok(response)
            .await?
            .json()
            .await
            .map_err(|e| miette!("{e}"))?;
        let batch = match body.items {
            SearchPageItems::Cards(cards) => cards,
            SearchPageItems::Notes(_) => break,
        };
        let batch_len = batch.len();
        all.extend(batch);
        if all.len() >= body.total || batch_len == 0 {
            break;
        }
        page += 1;
    }
    Ok(all)
}
