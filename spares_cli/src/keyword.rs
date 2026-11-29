use itertools::Itertools;
use miette::Error;
use miette::miette;
use reqwest::Client;
use spares_core::model::NoteId;
use spares_core::schema::note::MatchedKeywordResponse;
use spares_core::schema::note::SearchKeywordRequest;
use spares_core::schema::note::UnmatchedKeywordResponse;

use crate::args::KeywordArgs;
use crate::args::KeywordCommands;
use crate::utils::ensure_ok;

#[allow(clippy::too_many_lines)]
pub(crate) async fn handle(
    keyword_args: KeywordArgs,
    base_url: &str,
    client: &Client,
) -> Result<(), Error> {
    match keyword_args.command {
        KeywordCommands::List {
            short,
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/notes/keywords", base_url);
            let response = client.get(url).send().await.map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: Vec<(NoteId, String)> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            if short {
                println!("{}", response.iter().map(|(_, kw)| kw).unique().join("\n"));
            } else {
                let items: Vec<crate::json_output::KeywordEntryJson> = response
                    .into_iter()
                    .map(|(note_id, keyword)| crate::json_output::KeywordEntryJson {
                        note_id: note_id.letters(),
                        keyword,
                    })
                    .collect();
                crate::json_output::print_json(&items);
            }
        }
        KeywordCommands::Search {
            keyword,
            output_format: _,
            json: _,
        } => {
            let request = SearchKeywordRequest { keyword };
            let url = format!("{}/api/notes/search/keyword", base_url);
            let response = client
                .post(url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: Vec<MatchedKeywordResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            match response.into_iter().next() {
                Some(matched) => {
                    crate::json_output::print_json(&crate::json_output::MatchedKeywordJson::from(
                        matched,
                    ));
                }
                None => return Err(miette!("No matching keyword found")),
            }
        }
        KeywordCommands::Ranking {
            keyword,
            output_format: _,
            json: _,
        } => {
            let request = SearchKeywordRequest { keyword };
            let url = format!("{}/api/notes/search/keyword", base_url);
            let response = client
                .post(url)
                .json(&request)
                .send()
                .await
                .map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: Vec<MatchedKeywordResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::MatchedKeywordJson> =
                response.into_iter().map(Into::into).collect();
            crate::json_output::print_json(&items);
        }
        KeywordCommands::Unmatched {
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/notes/unmatched-keywords", base_url);
            let response = client.get(url).send().await.map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: Vec<UnmatchedKeywordResponse> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::UnmatchedKeywordJson> =
                response.into_iter().map(Into::into).collect();
            crate::json_output::print_json(&items);
        }
        KeywordCommands::Duplicate {
            output_format: _,
            json: _,
        } => {
            let url = format!("{}/api/notes/duplicate-keywords", base_url);
            let response = client.get(url).send().await.map_err(|e| miette!("{}", e))?;
            let response = ensure_ok(response).await?;
            let response: Vec<(String, Vec<NoteId>)> =
                response.json().await.map_err(|e| miette!("{}", e))?;
            let items: Vec<crate::json_output::DuplicateKeywordJson> = response
                .into_iter()
                .map(
                    |(keyword, note_ids)| crate::json_output::DuplicateKeywordJson {
                        keyword,
                        note_ids: note_ids.into_iter().map(NoteId::letters).collect(),
                    },
                )
                .collect();
            crate::json_output::print_json(&items);
        }
    }
    Ok(())
}
