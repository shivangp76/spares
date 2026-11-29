//! The "markdown" parser, which renders notes with pandoc.
//!
//! A note rendered whole, which is also the back of a card whose back is its note (`b:`'s
//! default), shows each cloze as its text in brackets, `[Paris]` for `{{[o:1]Paris}}`, as the Typst
//! template's `cl` does. The note's file keeps the clozes as written. Notes rendered before this
//! show their clozes as written until they are rendered again, e.g. with
//! `spares note generate --render --force-render`.
//!
//! # On the web
//!
//! Rendering a Markdown note also writes an HTML file next to its PDF, which the web app shows
//! instead of the PDF. This needs pandoc 3.12.1 or later, on your machine and on the server
//! (`setup_vps.sh` installs it). If the HTML would lose content that only the PDF can show, such
//! as raw LaTeX like a `TikZ` picture or math pandoc cannot convert to `MathML`, the web app shows the
//! PDF instead, and rendering logs why (with `RUST_LOG=warn`).
//!
//! - Set `"render": "pdf"` in a note's custom data to always show its PDF, or `"render": "html"`
//!   to show its HTML even if content is lost.
//! - Raw LaTeX meant only for the PDF, written as a ```` ```{=latex} ```` block, is left out of the
//!   HTML without falling back to the PDF.
//! - The card's ID at its first answer cloze (`card-3`), which PDF viewers search for to scroll to
//!   it, is in the HTML too. The web app leaves it out (`withoutCardId` in `src/markdownCard.ts`).
//! - Style the HTML with a pandoc defaults file at `markdown/web-defaults.yaml` in the config
//!   directory, e.g. with `css: [~/.config/spares/markdown/web.css]`. The PDF's `defaults_file` is
//!   not used for HTML. Math macros defined in its `header-includes` are unknown to the HTML, so
//!   notes using them show their PDF; define macros in the note itself to have them apply to both.
//! - A browser that keeps a copy of the collection converts the cards of notes changed there with
//!   pandoc's WebAssembly build, of the server's version, until the server renders them after the
//!   next sync (`src/local/pandoc.ts` in the web app). It gets the web defaults file at each sync,
//!   and leaves out what it names files with, such as `css` and `filters`, since it doesn't have
//!   them.

use std::ffi::OsString;
use std::fs::read_to_string;
use std::fs::remove_file;
use std::fs::write;
use std::ops::Range;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::LazyLock;

use cloze_parser::ClozeParser;
use fancy_regex::Captures;
use log::warn;
use serde::Deserialize;
use serde::Serialize;

use crate::Error;
use crate::LibraryError;
use crate::NoteErrorKind;
use crate::config::get_config_dir;
use crate::config::read_external_config;
use crate::helpers::get_or_compile_regex;
use crate::model::LinkRelation;
use crate::model::NoteId;
use crate::parsers::ClozeHiddenReplacement;
use crate::parsers::ClozeMatch;
use crate::parsers::ClozeReplacement;
use crate::parsers::ConstructFileDataType;
use crate::parsers::ConstructImageOcclusionType;
use crate::parsers::GenerateNoteFilesRequest;
use crate::parsers::LinkedNoteMatch;
use crate::parsers::NoteImportAction;
use crate::parsers::NoteSettingsKeys;
use crate::parsers::Parseable;
use crate::parsers::RenderDependencies;
use crate::parsers::RenderedFile;
use crate::parsers::WebRenderMode;
use crate::parsers::audio::AudioRef;
use crate::parsers::audio::find_audio_refs;
use crate::parsers::audio::regex_ranges;
use crate::parsers::construct_card_data;
use crate::parsers::generate_files::CardSide;
use crate::parsers::image_occlusion::ImageOcclusionData;
use crate::parsers::image_occlusion::construct_image_occlusion_from_image;
use crate::parsers::linked_note_raw_path;
use crate::parsers::render_command_output;
use crate::schema::note::LinkedNote;

mod cloze_parser;

/// Comments, code and math, where audio links are not found and text is not spoken.
const UNSPOKEN_REGEX: &str = r"(?s)<!--.*?-->|```.*?```|`[^`\n]*`|\$\$.*?\$\$|\$[^$\n]*\$";

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct MarkdownParserConfig {
    pub defaults_file: Option<String>,
}

/// Inspired by <https://github.com/st3v3nmw/obsidian-spaced-repetition>.
///
/// Adheres to the [CommonMark Spec](https://commonmark.org/help/).
///
/// See <https://allefeld.github.io/nerd-notes/Markdown/A%20writer's%20guide%20to%20Pandoc's%20Markdown.html>
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkdownParser {}

impl MarkdownParser {
    pub fn new() -> Self {
        Self {}
    }
}

impl Parseable for MarkdownParser {
    #[expect(clippy::unnecessary_literal_bound)]
    fn get_parser_name(&self) -> &str {
        "markdown"
    }

    fn get_linked_notes(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        let linked_notes_regex = get_linked_notes_regex();
        let linked_notes_data = linked_notes_regex
            .captures_iter(data)
            .filter_map(|c| c.unwrap().get(1).map(|x| x.start()..x.end()))
            .collect::<Vec<_>>();
        Ok(linked_notes_data)
    }

    fn get_linked_notes_with_relations(
        &self,
        data: &str,
    ) -> Result<Vec<LinkedNoteMatch>, LibraryError> {
        let linked_notes_regex = get_linked_notes_regex();
        let mut links = Vec::new();
        for cap in linked_notes_regex.captures_iter(data) {
            let cap = cap.unwrap();
            let Some(kw) = cap.get(1) else {
                continue;
            };
            let suffix = cap.get(2);
            let relation = parse_markdown_link_relation(data, suffix)?;
            links.push(LinkedNoteMatch {
                range: kw.start()..kw.end(),
                relation,
            });
        }
        Ok(links)
    }

    fn get_embedded_keywords(&self, _data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        Ok(vec![])
    }

    fn get_settings(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        let settings_regex = get_or_compile_regex(r"(?s)<!--- # ([^\n]*) --->").unwrap();
        let settings_data = settings_regex
            .captures_iter(data)
            .map(|c| c.unwrap().get(1).map(|x| x.start()..x.end()).unwrap())
            .collect::<Vec<_>>();
        Ok(settings_data)
    }

    fn get_clozes(&self, data: &str) -> Result<Vec<ClozeMatch>, LibraryError> {
        let mut all_clozes = Vec::new();
        let mut cloze_parser = ClozeParser::new(data);
        while let Some(cloze) = cloze_parser.next_cloze()? {
            all_clozes.push(cloze);
        }
        Ok(all_clozes.into_iter().flatten().collect::<Vec<_>>())
    }

    fn construct_cloze(&self, cloze_settings_string: &str) -> (String, String) {
        let cloze_settings_string_with_delim = if cloze_settings_string.is_empty() {
            cloze_settings_string.to_string()
        } else {
            format!("[{}]", cloze_settings_string)
        };
        let cloze_start = format!("{{{{{}", cloze_settings_string_with_delim);
        let cloze_end = "}}".to_string();
        (cloze_start, cloze_end)
    }

    fn typed_answer_text(&self, text: &str) -> String {
        // Links and images (`[text](url)`, `![alt](path)`) and spans (`[text]{.class}`) keep their
        // text. Then emphasis and code markers are removed.
        let links_regex = get_or_compile_regex(r"!?\[([^\]]*)\](?:\([^)]*\)|\{[^}]*\})").unwrap();
        let text = links_regex.replace_all(text, "$1");
        text.replace(['*', '_', '`'], "")
    }

    /// Each cloze as its text in square brackets, as `cl` in the Typst template shows it.
    fn note_render_source(&self, contents: String) -> String {
        replace_cloze_delimiters(&contents, r"\[", r"\]")
    }

    fn audio_refs(&self, text: &str) -> Vec<AudioRef> {
        // `[text](path)` or `[text](<path>)`, with an optional title, but not an image
        find_audio_refs(
            text,
            r#"(?<!!)\[[^\]]*\]\((?:<([^>\n]+)>|([^)\s]+))(?:\s+"[^"]*")?\)"#,
            UNSPOKEN_REGEX,
        )
    }

    fn unspoken_ranges(&self, text: &str) -> Vec<Range<usize>> {
        regex_ranges(UNSPOKEN_REGEX, text)
    }

    fn spoken_text(&self, text: &str) -> String {
        // HTML tags, headings, list markers and quotes are not read
        let markup_regex =
            get_or_compile_regex(r"(?m)<[^>\n]+>|^[ \t]*(?:#+|[-*+>]|\d+\.)[ \t]+").unwrap();
        self.typed_answer_text(&markup_regex.replace_all(text, " "))
    }

    fn construct_setting(&self, data: &str) -> String {
        format!("<!--- # {data} --->\n")
    }

    fn construct_comment(&self, data: &str) -> String {
        // Add trailing newline (POSIX convention)
        format!("<!--- {data} --->\n")
    }

    fn extract_comment<'a>(&self, data: &'a str) -> &'a str {
        data.strip_prefix("<!---")
            .and_then(|x| x.strip_suffix("--->"))
            .map_or(data, |x| x.trim())
    }

    fn construct_file_data(
        &self,
        output_type: ConstructFileDataType,
        request: &GenerateNoteFilesRequest,
        note_import_action: &NoteImportAction,
        include_separator: bool,
    ) -> String {
        construct_file_data(
            self,
            output_type,
            request,
            note_import_action,
            include_separator,
        )
    }

    fn construct_cloze_replacement(
        &self,
        cloze_replacement: &ClozeReplacement,
        side: CardSide,
        id: Option<&str>,
    ) -> String {
        match cloze_replacement {
            ClozeReplacement::Hidden(cloze_replacement) => match cloze_replacement {
                ClozeHiddenReplacement::ToAnswer { hint } => match (hint, id) {
                    (Some(hint), Some(id)) => {
                        format!("[{id} _____({})]{{.mark}}", escape_brackets(hint))
                    }
                    (Some(hint), None) => {
                        format!("[_____({})]{{.mark}}", escape_brackets(hint))
                    }
                    (None, Some(id)) => {
                        format!("[{id} _____]{{.mark}}")
                    }
                    (None, None) => "[_____]{.mark}".to_string(),
                },
                ClozeHiddenReplacement::NotToAnswer => match side {
                    CardSide::Front => "[_____(no answer)]{.mark}".to_string(),
                    CardSide::Back => "[_____]{.mark}".to_string(),
                },
            },
            ClozeReplacement::Reveal(data) => match id {
                Some(id) => format!("[{id} {data}]{{.mark}}"),
                None => format!("[{data}]{{.mark}}"),
            },
        }
    }

    fn construct_image_occlusion(
        &self,
        image_occlusion_data: &ImageOcclusionData,
        output_type: ConstructImageOcclusionType<'_>,
    ) -> String {
        fn construct_image(file_path: &Path, caption: &str) -> String {
            format!("![{}]({})\n", caption, file_path.display())
        }
        construct_image_occlusion_from_image(
            self,
            construct_image,
            image_occlusion_data,
            output_type,
        )
    }

    fn construct_image(&self, file_path: &Path) -> String {
        format!("![]({})", file_path.display())
    }

    fn construct_audio(&self, file_path: &Path) -> Option<String> {
        // Words, not an emoji, since pdflatex cannot typeset one
        Some(format!("[listen]({})", file_path.display()))
    }

    fn construct_linked_note(&self, keyword: &str) -> Option<String> {
        Some(format!("[{keyword}][li]"))
    }

    fn file_extension(&self) -> &'static str {
        "md"
    }

    fn default_template(&self) -> &'static str {
        include_str!("template.md")
    }

    fn render_file(
        &self,
        _aux_dir: &Path,
        output_text_filepath: &Path,
        _output_rendered_dir: &Path,
        output_rendered_filepath: &Path,
    ) -> Result<RenderedFile, Error> {
        let config = read_external_config().unwrap();
        render_pdf(
            self,
            output_text_filepath,
            output_rendered_filepath,
            config
                .parser
                .markdown
                .defaults_file
                .as_deref()
                .map(Path::new),
            &[],
        )
    }

    fn has_web_render(&self) -> bool {
        true
    }

    fn render_web_file(
        &self,
        output_text_filepath: &Path,
        output_rendered_filepath: &Path,
        output_web_filepath: &Path,
        mode: WebRenderMode,
        dependencies: &mut RenderDependencies,
    ) -> Result<(), String> {
        render_html(
            self,
            output_text_filepath,
            output_rendered_filepath,
            output_web_filepath,
            mode,
            dependencies,
            Some(web_defaults_filepath().as_path()).filter(|path| path.is_file()),
            &[],
        )
    }
}

/// Renders `output_text_filepath`, as `parser` reads it ([`Parseable::note_render_source`]), to
/// the PDF `output_rendered_filepath` with pandoc, the `defaults_file` if any, and `extra_args`,
/// such as `--pdf-engine=lualatex`, before the defaults file so that it can override them.
pub(crate) fn render_pdf(
    parser: &dyn Parseable,
    output_text_filepath: &Path,
    output_rendered_filepath: &Path,
    defaults_file: Option<&Path>,
    extra_args: &[OsString],
) -> Result<RenderedFile, Error> {
    // Output is rendered as a pdf. This is because some formats, like png, do not support text selection. Other formats, such as svg, do not have popular viewers on all platforms.
    // Pandoc logs the resources it loads, which are the dependencies besides the defaults file.
    let log_filepath = output_rendered_filepath.with_extension("pandoc-log.json");
    let input = PandocInput::new(
        parser,
        output_text_filepath,
        output_rendered_filepath.with_extension("pandoc-input.md"),
    )
    .map_err(|source| Error::Io {
        description: format!("Failed to read {}", output_text_filepath.display()),
        source,
    })?;
    let mut command = pandoc_command();
    command
        .arg("-o")
        .arg(output_rendered_filepath)
        .arg(input.path())
        .arg("--log")
        .arg(&log_filepath)
        .args(extra_args);
    if let Some(defaults_file) = defaults_file {
        check_defaults_file(defaults_file)?;
        command.arg("--defaults").arg(defaults_file);
    }
    let output = render_command_output(&mut command, "pandoc");
    let dependencies = output.as_ref().ok().map(|_| {
        record_dependencies(&log_filepath, defaults_file).unwrap_or_else(|e| {
            warn!(
                "Failed to record dependencies of {}: {e}",
                output_text_filepath.display()
            );
            RenderDependencies::default()
        })
    });
    let _ = remove_file(&log_filepath);
    Ok(RenderedFile {
        output: output?,
        dependencies: dependencies.unwrap_or_default(),
    })
}

/// Writes the HTML for web clients of `output_text_filepath` (see
/// [`Parseable::render_web_file`]) with pandoc, `web_defaults_file` if any, and `extra_args`,
/// before the defaults file so that it can override them.
#[allow(
    clippy::too_many_arguments,
    reason = "those of `render_web_file`, and the options"
)]
pub(crate) fn render_html(
    parser: &dyn Parseable,
    output_text_filepath: &Path,
    output_rendered_filepath: &Path,
    output_web_filepath: &Path,
    mode: WebRenderMode,
    dependencies: &mut RenderDependencies,
    web_defaults_file: Option<&Path>,
    extra_args: &[OsString],
) -> Result<(), String> {
    let log_filepath = output_rendered_filepath.with_extension("pandoc-web-log.json");
    let input = PandocInput::new(
        parser,
        output_text_filepath,
        output_rendered_filepath.with_extension("pandoc-web-input.md"),
    )
    .map_err(|e| format!("Failed to read {}: {e}", output_text_filepath.display()))?;
    if let Some(path) = web_defaults_file {
        check_defaults_file(path).map_err(|e| e.to_string())?;
    }
    let page_title = output_rendered_filepath
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut command = pandoc_command();
    command
        .arg(input.path())
        .arg("-o")
        .arg(output_web_filepath)
        .args(["-t", "html5", "--standalone", "--embed-resources"])
        .arg("--math-method=mathml")
        // Web clients style it like the app. The web defaults file can turn these back on.
        .arg("--metadata=document-css=false")
        .arg("--metadata")
        .arg(format!("pagetitle={page_title}"))
        .arg("--log")
        .arg(&log_filepath)
        .args(extra_args);
    // The PDF defaults file is never passed, since its options may not apply to HTML.
    if let Some(web_defaults_file) = web_defaults_file {
        command.arg("--defaults").arg(web_defaults_file);
    }
    let result = render_web_command(
        &mut command,
        &log_filepath,
        web_defaults_file,
        dependencies,
        mode,
    );
    let _ = remove_file(&log_filepath);
    result
}

/// A note's or card's file for `parser`, which writes Markdown as this parser does (see
/// [`Parseable::construct_file_data`]).
#[allow(clippy::let_and_return, reason = "Make note vs card data explicit")]
#[allow(clippy::too_many_lines, reason = "File data is long")]
pub(crate) fn construct_file_data(
    parser: &dyn Parseable,
    output_type: ConstructFileDataType,
    request: &GenerateNoteFilesRequest,
    note_import_action: &NoteImportAction,
    include_separator: bool,
) -> String {
    let GenerateNoteFilesRequest {
        note_id,
        note_data,
        keywords,
        linked_notes,
        custom_data,
        tags,
        // Already in `note_data` (see `construct_note_file_contents`)
        card_tags: _,
    } = request;
    let keywords_str = keywords.join(", ");
    let tags_str = tags.join(", ");
    let NoteSettingsKeys {
        action: action_key,
        action_add: action_add_key,
        settings_key_value_delim,
        custom_data: custom_data_key,
        note_id: note_id_key,
        ..
    } = parser.note_settings_keys();
    match output_type {
        ConstructFileDataType::Note => {
            let (note_data, mut linked_notes_string) =
                get_linked_notes_string(parser, note_data.as_str(), linked_notes.as_ref());
            if !linked_notes_string.is_empty() {
                // The blank line lets pandoc read the link definitions, which cannot interrupt
                // a paragraph.
                linked_notes_string = format!("\nLinked Notes:\n\n{}", linked_notes_string);
            }
            let custom_data_str = if custom_data.is_empty() {
                String::new()
            } else {
                let custom_data_str_content = serde_json::to_string(custom_data).unwrap();
                let custom_data_string = format!(
                    "{}{} {}",
                    custom_data_key.get_write(),
                    settings_key_value_delim,
                    custom_data_str_content.as_str(),
                );
                parser.construct_setting(custom_data_string.as_str())
            };
            let action_string = if matches!(note_import_action, NoteImportAction::Update(_)) {
                String::new()
            } else {
                let action_value = match note_import_action {
                    NoteImportAction::Add => action_add_key,
                    NoteImportAction::Update(_) | NoteImportAction::Delete(_) => unreachable!(),
                };
                parser.construct_setting(&format!(
                    "{}{} {}",
                    action_key.get_write(),
                    settings_key_value_delim,
                    action_value.get_write(),
                ))
            };
            let note_id_string = format!(
                "{}{} {}",
                note_id_key.get_write(),
                settings_key_value_delim,
                note_id.letters()
            );
            let keywords_string = format!("keywords{} {}", settings_key_value_delim, keywords_str);
            let tags_string = format!("tags{} {}", settings_key_value_delim, tags_str);
            let mut lines = vec![
                "\n".to_string(),
                action_string,
                // A note to add has no id yet: importing one with an id is an error.
                if matches!(note_import_action, NoteImportAction::Add) {
                    String::new()
                } else {
                    parser.construct_setting(&note_id_string)
                },
                parser.construct_setting(&keywords_string),
                parser.construct_setting(&tags_string),
                custom_data_str,
                parser.construct_comment("spares: note start"),
                note_data,
                "\n".to_string(),
                parser.construct_comment("spares: note end"),
                linked_notes_string,
                "\n".to_string(),
            ];
            if include_separator {
                lines.push("---".to_string());
            }
            let note_file_data = lines.into_iter().collect::<String>();
            note_file_data
        }
        ConstructFileDataType::Card(card_order, card_data, side) => {
            // The note's id, keywords and tags are shown beside the card instead of in it, so
            // changing them leaves the card's render up to date.
            let card_file_data = without_cloze_delimiters(&construct_card_data(
                parser, card_order, card_data, side, *note_id,
            ));
            link_card_links(parser, &card_file_data, linked_notes.as_ref())
        }
    }
}

/// The file pandoc reads for a raw file: the file itself, or, if rendering reads it otherwise
/// ([`Parseable::note_render_source`], as for a note with clozes), a copy as it is read, removed
/// when this is dropped. The copy is next to the rendered file, since the raw file may be in the
/// notes repository.
struct PandocInput<'a> {
    raw: &'a Path,
    copy: Option<PathBuf>,
}

impl<'a> PandocInput<'a> {
    fn new(parser: &dyn Parseable, raw: &'a Path, copy: PathBuf) -> std::io::Result<Self> {
        let contents = read_to_string(raw)?;
        let source = parser.note_render_source(contents.clone());
        if source == contents {
            return Ok(Self { raw, copy: None });
        }
        write(&copy, source)?;
        Ok(Self {
            raw,
            copy: Some(copy),
        })
    }

    fn path(&self) -> &Path {
        self.copy.as_deref().unwrap_or(self.raw)
    }
}

impl Drop for PandocInput<'_> {
    fn drop(&mut self) {
        if let Some(copy) = &self.copy {
            let _ = remove_file(copy);
        }
    }
}

/// Optional pandoc defaults file for the HTML for web clients. Devices that keep a copy get it too
/// (`spares_core::sync::devices::DeviceConfig`), for the cards they convert themselves.
/// `text` with its unmatched square brackets escaped, so that it can go inside a span such as
/// `[text]{.mark}`, which an unmatched `]` would end, or an unmatched `[` take the `]` of. A hint
/// can hold one, written as `\]` in its cloze's settings. Brackets already escaped, and those in
/// math, are left as they are.
fn escape_brackets(text: &str) -> String {
    let mut unmatched = Vec::new();
    let mut open = Vec::new();
    let mut in_math = false;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '$' => in_math = !in_math,
            '[' if !in_math => open.push(i),
            ']' if !in_math && open.pop().is_none() => unmatched.push(i),
            _ => {}
        }
    }
    unmatched.extend(open);
    let mut escaped = String::with_capacity(text.len() + unmatched.len());
    for (i, c) in text.char_indices() {
        if unmatched.contains(&i) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

pub fn web_defaults_filepath() -> PathBuf {
    get_config_dir().join("markdown").join("web-defaults.yaml")
}

fn render_web_command(
    command: &mut Command,
    log_filepath: &Path,
    web_defaults_file: Option<&Path>,
    dependencies: &mut RenderDependencies,
    mode: WebRenderMode,
) -> Result<(), String> {
    let output = render_command_output(command, "pandoc").map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "pandoc exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }
    let log = read_to_string(log_filepath)
        .map_err(|e| format!("Failed to read {}: {e}", log_filepath.display()))?;
    let messages: Vec<PandocLogMessage> =
        serde_json::from_str(&log).map_err(|e| format!("Failed to parse pandoc's log: {e}"))?;

    // The web defaults file and what it loads, such as stylesheets, are synced to the server like
    // the PDF's.
    dependencies.files.extend(loaded_resources_of(&messages));
    dependencies
        .files
        .extend(web_defaults_file.map(Path::to_path_buf));

    match mode {
        WebRenderMode::Auto => match messages.iter().find_map(content_loss) {
            Some(reason) => Err(reason),
            None => Ok(()),
        },
        WebRenderMode::Html | WebRenderMode::Pdf => Ok(()),
    }
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum PandocLogMessage {
    LoadedResource {
        from: String,
    },
    /// `contents` is the pandoc AST element, e.g. `{"t":"RawBlock","c":["tex","..."]}`.
    BlockNotRendered {
        contents: serde_json::Value,
    },
    InlineNotRendered {
        contents: serde_json::Value,
    },
    CouldNotConvertTeXMath {
        contents: String,
    },
    #[serde(other)]
    Other,
}

/// Why the HTML lost content according to a log message of its render, if it did.
fn content_loss(message: &PandocLogMessage) -> Option<String> {
    match message {
        PandocLogMessage::BlockNotRendered { contents }
        | PandocLogMessage::InlineNotRendered { contents } => {
            is_content_loss(contents).then(|| match raw_contents(contents) {
                Some((_, text)) => format!("raw TeX: {}", shorten(text)),
                None => format!("not rendered: {}", shorten(&contents.to_string())),
            })
        }
        PandocLogMessage::CouldNotConvertTeXMath { contents } => {
            Some(format!("math: {}", shorten(contents)))
        }
        PandocLogMessage::LoadedResource { .. } | PandocLogMessage::Other => None,
    }
}

/// Whether an element the HTML writer did not render lost content. Explicit raw elements for
/// another format (e.g. ```` ```{=latex} ````) are only meant for that format. Implicit raw TeX
/// that only defines macros was already applied by pandoc.
fn is_content_loss(contents: &serde_json::Value) -> bool {
    match raw_contents(contents) {
        Some(("tex", text)) => !only_defines_macros(text),
        Some(_) => false,
        None => true,
    }
}

/// The format and text of a raw block or inline.
fn raw_contents(contents: &serde_json::Value) -> Option<(&str, &str)> {
    if !matches!(contents.get("t")?.as_str()?, "RawBlock" | "RawInline") {
        return None;
    }
    match contents.get("c")?.as_array()?.as_slice() {
        [format, text] => Some((format.as_str()?, text.as_str()?)),
        _ => None,
    }
}

/// Whether `tex` consists only of macro definitions, such as `\newcommand{\R}{\mathbb{R}}`.
/// Conservative: anything it does not recognize is not a definition.
fn only_defines_macros(tex: &str) -> bool {
    const DEFINITIONS: [&str; 6] = [
        "newcommand",
        "renewcommand",
        "providecommand",
        "def",
        "gdef",
        "DeclareMathOperator",
    ];
    let mut chars = tex.chars().peekable();
    let mut depth = 0_usize;
    let mut found_definition = false;
    // Whether the next control sequence at the top level is the name being defined
    let mut expects_name = false;
    while let Some(c) = chars.next() {
        match c {
            '%' => {
                // Comment until the end of the line
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '{' | '[' => {
                if depth == 0 {
                    expects_name = false;
                }
                depth += 1;
            }
            '}' | ']' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            '\\' => {
                let mut name = String::new();
                while let Some(&c) = chars.peek() {
                    if !c.is_ascii_alphabetic() {
                        break;
                    }
                    name.push(c);
                    chars.next();
                }
                if name.is_empty() {
                    // A control symbol, such as `\{`
                    chars.next();
                }
                if depth > 0 {
                    continue;
                }
                if DEFINITIONS.contains(&name.as_str()) {
                    found_definition = true;
                    expects_name = true;
                } else if expects_name {
                    expects_name = false;
                } else {
                    return false;
                }
            }
            _ if depth > 0 => {}
            c if c.is_whitespace() || c == '*' || c == '#' || c.is_ascii_digit() => {}
            _ => return false,
        }
    }
    found_definition && depth == 0
}

fn shorten(text: &str) -> String {
    const MAX_CHARS: usize = 60;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= MAX_CHARS {
        text
    } else {
        let shortened = text.chars().take(MAX_CHARS).collect::<String>();
        format!("{shortened}…")
    }
}

/// The [`RenderDependencies`] of a rendered file, from the resources in pandoc's log and the
/// defaults file. Files that are only referenced by the defaults file, such as a template, are not
/// logged, so they are not included.
fn record_dependencies(
    log_filepath: &Path,
    defaults_file: Option<&Path>,
) -> Result<RenderDependencies, String> {
    let log = read_to_string(log_filepath)
        .map_err(|e| format!("Failed to read {}: {e}", log_filepath.display()))?;
    let mut files = loaded_resources(&log)?;
    if let Some(defaults_file) = defaults_file {
        files.extend(find_defaults_file(defaults_file));
    }
    Ok(RenderDependencies {
        files,
        packages: Vec::new(),
    })
}

/// Absolute paths of the local files pandoc loaded according to its JSON log.
fn loaded_resources(log: &str) -> Result<Vec<PathBuf>, String> {
    let messages: Vec<PandocLogMessage> = serde_json::from_str(log).map_err(|e| e.to_string())?;
    Ok(loaded_resources_of(&messages))
}

fn loaded_resources_of(messages: &[PandocLogMessage]) -> Vec<PathBuf> {
    messages
        .iter()
        .filter_map(|message| match message {
            PandocLogMessage::LoadedResource { from } => Some(PathBuf::from(from)),
            _ => None,
        })
        // Skips URLs.
        .filter(|path| path.is_absolute())
        .collect()
}

/// Whether `path` (canonicalized) is inside the collection's config directory or one of the host's
/// configured `render.read_dirs`.
#[cfg(not(target_family = "wasm"))]
fn is_allowed_defaults_path(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    let mut allowed = vec![get_config_dir()];
    allowed.extend(crate::render::config().read_dirs);
    allowed
        .iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .any(|dir| real.starts_with(dir))
}

#[cfg(target_family = "wasm")]
fn is_allowed_defaults_path(_path: &Path) -> bool {
    false
}

/// The path of a defaults file given to `pandoc --defaults`. Like pandoc, looks relative to the
/// working directory, which is the config directory (see [`pandoc_command`]), then in the
/// `defaults` directory of pandoc's user data directory. Refuses paths outside the collection's
/// config directory and the host's configured `render.read_dirs`.
fn find_defaults_file(defaults_file: &Path) -> Option<PathBuf> {
    if defaults_file
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let defaults_file = if defaults_file.extension().is_none() {
        defaults_file.with_extension("yaml")
    } else {
        defaults_file.to_path_buf()
    };
    let in_config_dir = get_config_dir().join(&defaults_file);
    if in_config_dir.is_file() {
        return is_allowed_defaults_path(&in_config_dir).then_some(in_config_dir);
    }
    let path = pandoc_user_data_dir().join("defaults").join(defaults_file);
    (path.is_file() && is_allowed_defaults_path(&path)).then_some(path)
}

/// Refuses a defaults file outside allowed directories or one that would have pandoc run other
/// programs (see [`crate::render::check_pandoc_defaults`]).
pub(crate) fn check_defaults_file(defaults_file: &Path) -> Result<(), Error> {
    if defaults_file
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(Error::Library(LibraryError::InvalidConfig(format!(
            "pandoc defaults file `{}` cannot contain `..`",
            defaults_file.display()
        ))));
    }
    if defaults_file.is_absolute() && !is_allowed_defaults_path(defaults_file) {
        return Err(Error::Library(LibraryError::InvalidConfig(format!(
            "pandoc defaults file `{}` is outside the collection's config directory",
            defaults_file.display()
        ))));
    }
    let Some(path) = find_defaults_file(defaults_file) else {
        return Ok(());
    };
    let contents = std::fs::read_to_string(&path).map_err(|e| Error::Io {
        description: format!("Failed to read {}", path.display()),
        source: e,
    })?;
    crate::render::check_pandoc_defaults(&contents, &path)
}

/// The collection's pandoc user data directory, `pandoc` in its config directory, which renders
/// read defaults files, templates and the like from instead of the host's own. Each collection has
/// its own, so users never read each other's.
pub fn pandoc_user_data_dir() -> PathBuf {
    get_config_dir().join("pandoc")
}

/// `pandoc`, run in the collection's config directory with its own user data directory, so a
/// relative defaults file is the collection's.
pub(crate) fn pandoc_command() -> Command {
    let mut command = Command::new("pandoc");
    command
        .arg("--data-dir")
        .arg(pandoc_user_data_dir())
        .current_dir(get_config_dir());
    command
}

/// The version of the pandoc that renders notes, e.g. `3.12.1`, if it runs.
pub fn pandoc_version() -> Option<&'static str> {
    pandoc_version_output()?
        .lines()
        .next()?
        .strip_prefix("pandoc ")
        .map(str::trim)
}

/// `pandoc --version`, run once.
fn pandoc_version_output() -> Option<&'static str> {
    static OUTPUT: LazyLock<Option<String>> = LazyLock::new(|| {
        let output = Command::new("pandoc").arg("--version").output().ok()?;
        String::from_utf8(output.stdout).ok()
    });
    OUTPUT.as_deref()
}

/// <https://pandoc.org/MANUAL.html?pandocs-markdown#reference-links>
///
/// Matches `[keyword][li]`, numbered `[keyword][li1]`, and relation-qualified links such as
/// `[keyword][li:dependent]`, `[keyword][li:related]`, or `[keyword][li1:dependent]`.
fn get_linked_notes_regex() -> Arc<fancy_regex::Regex> {
    get_or_compile_regex(r"(?m)\[([^\]]*)\]\[li([^\]]*)?\]").unwrap()
}

fn parse_markdown_link_relation(
    data: &str,
    suffix: Option<fancy_regex::Match<'_>>,
) -> Result<LinkRelation, LibraryError> {
    let Some(suffix_match) = suffix else {
        return Ok(LinkRelation::Prerequisite);
    };
    let text = suffix_match.as_str();
    if text.is_empty() || text.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(LinkRelation::Prerequisite);
    }
    if let Some((num, rel_name)) = text.split_once(':')
        && (num.is_empty() || num.bytes().all(|b| b.is_ascii_digit()))
        && let Some(rel) = LinkRelation::from_name(rel_name.trim())
    {
        return Ok(rel);
    }
    Err(LibraryError::Note(NoteErrorKind::InvalidSettings {
        description: format!("`[li{text}]` has an invalid link relation."),
        advice: Some(
            "Write `[keyword][li:dependent]` for a link to a note that builds on this one, \
             `[keyword][li:related]` for one where neither builds on the other, or \
             `[keyword][li]` for a prerequisite."
                .to_string(),
        ),
        src: data.to_string(),
        at: (suffix_match.start()..suffix_match.end()).into(),
    }))
}

fn markdown_link_label(n: usize, relation: LinkRelation) -> String {
    match relation {
        LinkRelation::Prerequisite => format!("li{n}"),
        LinkRelation::Dependent => format!("li{n}:dependent"),
        LinkRelation::Related => format!("li{n}:related"),
    }
}

/// The file `link` to `linked_note_id` points at, which the web app opens the note for: the
/// linked note's own, whatever its parser.
fn linked_note_path(parser: &dyn Parseable, link: &LinkedNote, linked_note_id: NoteId) -> PathBuf {
    linked_note_raw_path(parser, link.linked_parser_name.as_deref(), linked_note_id)
}

/// A card's file with its links to other notes made inline links, as `[text](<path> "title")`,
/// or plain text for a link to a keyword no note has.
///
/// A note's file defines its links once, after the note (see [`get_linked_notes_string`]), and
/// numbers them in order. A card has no such definitions, and a hidden cloze can take a link out
/// of it, so its links are found by their text instead, which is the keyword they searched for.
/// Without this, pandoc would show a card's links as written, brackets and all.
fn link_card_links(
    parser: &dyn Parseable,
    card_data: &str,
    linked_notes: Option<&Vec<LinkedNote>>,
) -> String {
    get_linked_notes_regex()
        .replace_all(card_data, |caps: &Captures<'_, str>| {
            let text = &caps[1];
            let target = linked_notes
                .into_iter()
                .flatten()
                .find(|link| link.searched_keyword == text)
                .and_then(|link| {
                    Some((link, link.linked_note_id?, link.matched_keyword.as_ref()?))
                });
            match target {
                Some((link, id, matched)) => format!(
                    "[{text}](<{}> \"{text} -> {matched}\")",
                    linked_note_path(parser, link, id).display()
                ),
                None => text.to_string(),
            }
        })
        .into_owned()
}

/// `note_data` with its links numbered in order, as `[text][liN]`, and what goes under the
/// `Linked Notes:` label after the note: a numbered list of the links, as LaTeX and Typst notes
/// show, then the definitions of `liN`. pandoc shows definitions nowhere, so without the list the
/// label would stand over nothing. The list's links are inline, so that they are not read back as
/// links of the note (see [`get_linked_notes_regex`]).
fn get_linked_notes_string(
    parser: &dyn Parseable,
    note_data: &str,
    linked_notes_opt: Option<&Vec<LinkedNote>>,
) -> (String, String) {
    let Some(linked_notes) = linked_notes_opt else {
        return (note_data.to_string(), String::new());
    };
    // Order all linked notes in `note_data` sequentially, preserving non-prerequisite relations.
    let mut count = 0;
    let linked_notes_regex = get_linked_notes_regex();
    let new_note_data = linked_notes_regex.replace_all(note_data, |caps: &Captures<'_, str>| {
        count += 1;
        let relation = linked_notes
            .get(count - 1)
            .map_or(LinkRelation::Prerequisite, |l| l.relation);
        let label = markdown_link_label(count, relation);
        format!("[{}][{label}]", &caps[1])
    });

    let (items, definitions): (Vec<String>, Vec<String>) = linked_notes
        .iter()
        .enumerate()
        .map(|(i, linked_note_request)| {
            let LinkedNote {
                searched_keyword,
                linked_note_id,
                matched_keyword,
                relation,
                ..
            } = linked_note_request;
            assert_eq!(linked_note_id.is_some(), matched_keyword.is_some());
            let n = i + 1;
            let label = markdown_link_label(n, *relation);
            match (linked_note_id, matched_keyword) {
                (None, None) => (
                    format!("{n}. {searched_keyword} -> (no match found)"),
                    format!("[{label}]: -"),
                ),
                (Some(linked_note_id), Some(matched_keyword)) => {
                    let path = linked_note_path(parser, linked_note_request, *linked_note_id);
                    let title = format!("{searched_keyword} -> {matched_keyword}");
                    (
                        format!("{n}. [{title}](<{}> \"{title}\")", path.display()),
                        format!("[{label}]: {} \"{title}\"", path.display()),
                    )
                }
                (None, Some(_)) | (Some(_), None) => unreachable!(),
            }
        })
        .unzip();
    let linked_notes_string = if linked_notes.is_empty() {
        String::new()
    } else {
        format!("{}\n\n{}", items.join("\n"), definitions.join("\n"))
    };
    (new_note_data.to_string(), linked_notes_string)
}

/// `card_data` without the delimiters of the clozes it still has: the note's other cards', which
/// show as their text. pandoc, unlike LaTeX and Typst with their templates, would show them as
/// written, e.g. `{{[o:2]Paris}}`.
fn without_cloze_delimiters(card_data: &str) -> String {
    replace_cloze_delimiters(card_data, "", "")
}

/// `data` with the delimiters of each cloze, its settings included, replaced by `start` and `end`.
fn replace_cloze_delimiters(data: &str, start: &str, end: &str) -> String {
    let mut delimiters = Vec::new();
    let mut cloze_parser = ClozeParser::new(data);
    while let Ok(Some(clozes)) = cloze_parser.next_cloze() {
        for cloze in clozes {
            delimiters.extend([(cloze.start_match, start), (cloze.end_match, end)]);
        }
    }
    delimiters.sort_by_key(|(range, _)| range.start);
    let mut text = String::with_capacity(data.len());
    let mut at = 0;
    for (delimiter, replacement) in delimiters {
        text.push_str(&data[at..delimiter.start]);
        text.push_str(replacement);
        at = delimiter.end;
    }
    text.push_str(&data[at..]);
    text
}

#[cfg(test)]
pub mod tests {
    use std::path::PathBuf;

    use super::get_linked_notes_string;
    use super::loaded_resources;
    use crate::parsers::ClozeMatch;
    use crate::parsers::Parseable;
    use crate::parsers::impls::markdown::MarkdownParser;
    use crate::schema::note::LinkedNote;

    #[test]
    fn test_markdown_linked_notes() {
        let parser: Box<dyn Parseable> = Box::new(MarkdownParser::new());
        let note_data = "Third {{[o:1] Cloze here, linking to [keyword 1][li], [keyword 1.5][li], and [keyword 2][li] }}";
        let linked_notes_res = parser.get_linked_notes(note_data);
        assert!(linked_notes_res.is_ok());
        assert_eq!(linked_notes_res.unwrap().len(), 3);
    }

    #[test]
    fn test_markdown_link_relations() {
        use crate::model::LinkRelation;
        let parser: Box<dyn Parseable> = Box::new(MarkdownParser::new());
        let note_data = "See [A][li], [B][li:dependent], [C][li:related], [D][li2:dependent], and [E][li1:prerequisite].";
        let links = parser.get_linked_notes_with_relations(note_data).unwrap();
        let pairs: Vec<(&str, LinkRelation)> = links
            .into_iter()
            .map(|m| (&note_data[m.range], m.relation))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("A", LinkRelation::Prerequisite),
                ("B", LinkRelation::Dependent),
                ("C", LinkRelation::Related),
                ("D", LinkRelation::Dependent),
                ("E", LinkRelation::Prerequisite),
            ]
        );
        assert!(
            parser
                .get_linked_notes_with_relations("Bad [X][li:bogus]")
                .is_err()
        );
        // Round-trip through get_linked_notes_string preserves non-prerequisite relations.
        let rendered_links = vec![
            LinkedNote {
                searched_keyword: "A".to_string(),
                linked_note_id: Some("aaa".parse().unwrap()),
                matched_keyword: Some("A".to_string()),
                relation: LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
            LinkedNote {
                searched_keyword: "B".to_string(),
                linked_note_id: Some("aab".parse().unwrap()),
                matched_keyword: Some("B".to_string()),
                relation: LinkRelation::Dependent,
                linked_parser_name: None,
            },
            LinkedNote {
                searched_keyword: "C".to_string(),
                linked_note_id: Some("aac".parse().unwrap()),
                matched_keyword: Some("C".to_string()),
                relation: LinkRelation::Related,
                linked_parser_name: None,
            },
        ];
        let (numbered, defs) = get_linked_notes_string(
            parser.as_ref(),
            "[A][li] [B][li:dependent] [C][li:related]",
            Some(&rendered_links),
        );
        assert_eq!(numbered, "[A][li1] [B][li2:dependent] [C][li3:related]");
        assert!(defs.contains("[li1]: "), "{defs}");
        assert!(defs.contains("[li2:dependent]: "), "{defs}");
        assert!(defs.contains("[li3:related]: "), "{defs}");
        let reparsed: Vec<LinkRelation> = parser
            .get_linked_notes_with_relations(&numbered)
            .unwrap()
            .into_iter()
            .map(|m| m.relation)
            .collect();
        assert_eq!(
            reparsed,
            vec![
                LinkRelation::Prerequisite,
                LinkRelation::Dependent,
                LinkRelation::Related
            ]
        );
    }

    #[test]
    fn test_markdown_get_linked_notes_string() {
        let parser: Box<dyn Parseable> = Box::new(MarkdownParser::new());
        let original_note_data = "Third {{[o:1] Cloze here, linking to [keyword 1][li], [keyword 1.5][li], and [keyword 2][li] }}";
        let linked_notes_opt = Some(vec![
            LinkedNote {
                searched_keyword: "keyword 1".to_string(),
                linked_note_id: Some("aaa".parse().unwrap()),
                matched_keyword: Some("keyword 1".to_string()),
                relation: crate::model::LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
            LinkedNote {
                searched_keyword: "keyword 1.5".to_string(),
                linked_note_id: Some("aaa".parse().unwrap()),
                matched_keyword: Some("keyword 1".to_string()),
                relation: crate::model::LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
            LinkedNote {
                searched_keyword: "keyword 2".to_string(),
                linked_note_id: Some("aab".parse().unwrap()),
                matched_keyword: Some("keyword 2".to_string()),
                relation: crate::model::LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
        ]);
        let (new_note_data, linked_notes_string) = get_linked_notes_string(
            parser.as_ref(),
            original_note_data,
            linked_notes_opt.as_ref(),
        );
        let expected_new_note_data = "Third {{[o:1] Cloze here, linking to [keyword 1][li1], [keyword 1.5][li2], and [keyword 2][li3] }}";
        assert_eq!(new_note_data, expected_new_note_data);
        let expected_linked_notes_string = "\
1. [keyword 1 -> keyword 1](</tmp/spares/data/notes/markdown/aaa.md> \"keyword 1 -> keyword 1\")
2. [keyword 1.5 -> keyword 1](</tmp/spares/data/notes/markdown/aaa.md> \"keyword 1.5 -> keyword 1\")
3. [keyword 2 -> keyword 2](</tmp/spares/data/notes/markdown/aab.md> \"keyword 2 -> keyword 2\")

[li1]: /tmp/spares/data/notes/markdown/aaa.md \"keyword 1 -> keyword 1\"
[li2]: /tmp/spares/data/notes/markdown/aaa.md \"keyword 1.5 -> keyword 1\"
[li3]: /tmp/spares/data/notes/markdown/aab.md \"keyword 2 -> keyword 2\"";
        assert_eq!(linked_notes_string, expected_linked_notes_string);
    }

    /// A link to a note of another parser points at that note's file, in its parser's directory
    /// and with its extension, in the note and in its cards
    #[test]
    fn test_markdown_links_to_another_parser() {
        use crate::parsers::impls::typst::TypstParser;
        use crate::parsers::linked_note_raw_path;

        let parser = MarkdownParser::new();
        let id = "aaa".parse().unwrap();
        let links = vec![LinkedNote {
            searched_keyword: "target".to_string(),
            linked_note_id: Some(id),
            matched_keyword: Some("target".to_string()),
            relation: crate::model::LinkRelation::Prerequisite,
            linked_parser_name: Some("typst".to_string()),
        }];
        let typst_path = linked_note_raw_path(&TypstParser::new(), None, id);
        assert_eq!(typst_path.extension().unwrap(), "typ");
        let typst_path = typst_path.display().to_string();
        let (_, list) = get_linked_notes_string(&parser, "Links to [target][li]", Some(&links));
        assert_eq!(list.matches(&typst_path).count(), 2, "{list}");
        let card = super::link_card_links(&parser, "Links to [target][li]", Some(&links));
        assert!(card.contains(&typst_path), "{card}");
    }

    /// A card's links point at their notes inline, found by their text, since a card has no link
    /// definitions and a hidden cloze can take some of its links out. A link to a keyword no note
    /// has is plain text.
    #[test]
    fn test_markdown_card_links() {
        let parser = MarkdownParser::new();
        let linked_notes = vec![
            LinkedNote {
                searched_keyword: "keyword 1".to_string(),
                linked_note_id: Some("aaa".parse().unwrap()),
                matched_keyword: Some("Keyword 1".to_string()),
                relation: crate::model::LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
            LinkedNote {
                searched_keyword: "keyword 2".to_string(),
                linked_note_id: None,
                matched_keyword: None,
                relation: crate::model::LinkRelation::Prerequisite,
                linked_parser_name: None,
            },
        ];
        // The first link was in a cloze this card hides
        let card = "[_____]{.mark}, then [keyword 2][li] and [keyword 1][li].";
        assert_eq!(
            super::link_card_links(&parser, card, Some(&linked_notes)),
            "[_____]{.mark}, then keyword 2 and [keyword 1](</tmp/spares/data/notes/markdown/aaa.md> \"keyword 1 -> Keyword 1\")."
        );
        assert_eq!(
            super::link_card_links(&parser, card, None),
            "[_____]{.mark}, then keyword 2 and keyword 1."
        );
    }

    #[test]
    fn test_markdown_clozes_math_mode() {
        let parser: Box<dyn Parseable> = Box::new(MarkdownParser::new());
        let note_data = "Test {{[o:1] $3^{2^{2}}$}}";
        let clozes_res = parser.get_clozes(note_data);
        assert!(clozes_res.is_ok());
        let clozes = clozes_res.unwrap();
        assert_eq!(
            clozes,
            vec![ClozeMatch {
                start_match: 5..12,
                end_match: 24..26,
                settings_match: 8..11,
            }]
        );
    }

    /// A card shows the note's other clozes as their text, and its own as a `.mark` span.
    #[test]
    fn test_markdown_card_other_clozes() {
        use crate::ids::NoteId;
        use crate::parsers::construct_card_data;
        use crate::parsers::generate_files::CardSide;
        use crate::parsers::get_cards;

        let parser = MarkdownParser::new();
        let data =
            "Spain: {{[o:1]Madrid}}, France: {{[o:2]Paris}}, $3^{2^{2}}$ {{Rome {{[o:4]Lazio}}}}";
        let cards = get_cards(&parser, None, data, false, false).unwrap();
        let card = |order: usize, side| {
            super::without_cloze_delimiters(&construct_card_data(
                &parser,
                order,
                &cards[order - 1],
                side,
                NoteId::from_packed(1 << 8),
            ))
        };
        assert_eq!(
            card(2, CardSide::Front),
            "Spain: Madrid, France: [card-2 _____]{.mark}, $3^{2^{2}}$ Rome Lazio"
        );
        assert_eq!(
            card(4, CardSide::Back),
            "Spain: Madrid, France: Paris, $3^{2^{2}}$ Rome [card-4 Lazio]{.mark}"
        );
    }

    /// A note's file, rendered as the back of a card whose back is the note, shows each cloze as its
    /// text in brackets, as Typst's template does.
    #[test]
    fn test_markdown_note_render_source() {
        let parser = MarkdownParser::new();
        assert_eq!(
            parser.note_render_source(
                "Spain: {{[o:1]Madrid}}, {{ $3^{2^{2}}$}} {{Rome {{[o:4;h:region]Lazio}}}}".into()
            ),
            r"Spain: \[Madrid\], \[ $3^{2^{2}}$\] \[Rome \[Lazio\]\]"
        );
        let plain = "No clozes, `{x}` and [a link](/a.md)".to_string();
        assert_eq!(parser.note_render_source(plain.clone()), plain);
    }

    #[test]
    fn test_loaded_resources() {
        let log = r#"[
            {"type": "LoadedResource", "verbosity": "INFO", "for": "header.tex", "from": "/home/a/.config/pandoc/defaults/header.tex"},
            {"type": "LoadedResource", "verbosity": "INFO", "for": "https://example.com/a.png", "from": "https://example.com/a.png"},
            {"type": "Extracting", "verbosity": "INFO", "path": "/tmp/media/a.png"},
            {"type": "MakePDFInfo", "verbosity": "INFO", "contents": "/tmp/media", "description": "Temp dir:"}
        ]"#;
        assert_eq!(
            loaded_resources(log).unwrap(),
            [PathBuf::from("/home/a/.config/pandoc/defaults/header.tex")]
        );
    }

    mod web_render {
        use std::fs::read_to_string;
        use std::fs::write;
        use std::path::PathBuf;

        use super::super::MarkdownParser;
        use super::super::PandocLogMessage;
        use super::super::content_loss;
        use super::super::only_defines_macros;
        use crate::parsers::Parseable;
        use crate::parsers::RenderDependencies;
        use crate::parsers::WebRenderMode;

        /// A 1x1 PNG.
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99,
            0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];

        fn test_dir(name: &str) -> PathBuf {
            let dir = std::env::temp_dir()
                .join(format!("spares-web-render-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        /// Renders `markdown` to HTML in a new directory, returning the result and the HTML path.
        fn render(
            name: &str,
            markdown: &str,
            mode: WebRenderMode,
        ) -> (Result<(), String>, PathBuf) {
            let dir = test_dir(name);
            let text = dir.join("0001.md");
            write(&text, markdown).unwrap();
            let html = dir.join("0001.html");
            let result = MarkdownParser::new().render_web_file(
                &text,
                &dir.join("0001.pdf"),
                &html,
                mode,
                &mut RenderDependencies::default(),
            );
            (result, html)
        }

        fn loss(markdown: &str) -> Option<String> {
            render("loss", markdown, WebRenderMode::Auto).0.err()
        }

        #[test]
        fn test_only_defines_macros() {
            for tex in [
                r"\newcommand{\R}{\mathbb{R}}",
                r"\newcommand{\norm}[1]{\left\lVert#1\right\rVert}",
                "\\renewcommand*{\\a}{b} % comment\n\\def\\c#1{d#1}",
                r"\DeclareMathOperator{\tr}{tr}",
                r"\def\e{\{}",
            ] {
                assert!(only_defines_macros(tex), "{tex}");
            }
            for tex in [
                r"\begin{tikzpicture}\draw (0,0);\end{tikzpicture}",
                r"\newcommand{\R}{\mathbb{R}} \hrulefill",
                r"\newcommand{\R}{\mathbb{R}} text",
                r"\textcolor{red}{x}",
                "",
                r"\newcommand{\R}{",
            ] {
                assert!(!only_defines_macros(tex), "{tex}");
            }
        }

        #[test]
        fn test_content_loss_from_log() {
            let log = r#"[
                {"type": "BlockNotRendered", "verbosity": "INFO", "contents": {"t": "RawBlock", "c": ["tex", "\\newcommand{\\R}{x}"]}},
                {"type": "BlockNotRendered", "verbosity": "INFO", "contents": {"t": "RawBlock", "c": ["latex", "\\hrulefill"]}},
                {"type": "NoLangSpecified", "verbosity": "INFO"},
                {"type": "LoadedResource", "verbosity": "INFO", "for": "a.png", "from": "/a.png"},
                {"type": "BlockNotRendered", "verbosity": "INFO", "contents": {"t": "RawBlock", "c": ["tex", "\\begin{tikzpicture}\\end{tikzpicture}"]}},
                {"type": "InlineNotRendered", "verbosity": "INFO", "contents": {"t": "RawInline", "c": ["tex", "\\textcolor{red}{hi}"]}},
                {"type": "CouldNotConvertTeXMath", "verbosity": "WARNING", "contents": "\\foo{x}", "message": "..."}
            ]"#;
            let messages: Vec<PandocLogMessage> = serde_json::from_str(log).unwrap();
            let reasons = messages.iter().filter_map(content_loss).collect::<Vec<_>>();
            assert_eq!(
                reasons,
                [
                    r"raw TeX: \begin{tikzpicture}\end{tikzpicture}",
                    r"raw TeX: \textcolor{red}{hi}",
                    r"math: \foo{x}",
                ]
            );
        }

        #[test]
        fn test_render_web_file_plain_note() {
            let dir = test_dir("plain");
            let image = dir.join("a.png");
            write(&image, PNG).unwrap();
            let text = dir.join("0001.md");
            write(
                &text,
                format!(
                    "# Title\n\n- item with $x^2$\n\n![a]({})\n",
                    image.display()
                ),
            )
            .unwrap();
            let rendered = dir.join("0001.pdf");
            let html = dir.join("0001.html");
            let mut dependencies = RenderDependencies::default();
            MarkdownParser::new()
                .render_web_file(
                    &text,
                    &rendered,
                    &html,
                    WebRenderMode::Auto,
                    &mut dependencies,
                )
                .unwrap();
            let html = read_to_string(html).unwrap();
            assert!(!html.contains("<script"));
            assert!(html.contains("data:image/png"));
            assert!(html.contains("<math"));
            // The image is recorded so sync copies it to the server
            assert!(dependencies.files.contains(&image));
        }

        /// A note's file keeps its clozes as written, which the HTML shows as their text.
        #[test]
        fn test_render_web_file_note_clozes() {
            let markdown = "Capital: {{[o:1]Paris}}\n";
            let (result, html) = render("note-clozes", markdown, WebRenderMode::Auto);
            result.unwrap();
            let html_text = read_to_string(&html).unwrap();
            assert!(html_text.contains("Capital: [Paris]"), "{html_text}");
            let dir = html.parent().unwrap();
            assert_eq!(read_to_string(dir.join("0001.md")).unwrap(), markdown);
            // The copy pandoc read is gone
            let left = std::fs::read_dir(dir)
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains("input"))
                .collect::<Vec<_>>();
            assert!(left.is_empty(), "{left:?}");
        }

        #[test]
        fn test_render_web_file_content_loss() {
            let tikz = "\\begin{tikzpicture}\n\\draw (0,0) -- (1,1);\n\\end{tikzpicture}\n";
            assert!(loss(tikz).unwrap().starts_with("raw TeX"));
            assert!(loss("Some \\textcolor{red}{text}.").is_some());
            assert!(loss("$\\foo{x}$").unwrap().starts_with("math"));
            assert_eq!(loss("\\newcommand{\\R}{\\mathbb{R}}\n\n$\\R$"), None);
            assert_eq!(loss("```{=latex}\n\\vspace{1em}\n```\n\nText"), None);
            assert!(loss("\\vspace{1em}\n\nText").is_some());
            // `html` keeps the HTML anyway
            let (result, _) = render("html-mode", tikz, WebRenderMode::Html);
            result.unwrap();
        }

        #[test]
        fn test_render_web_file_missing_image() {
            let (result, _) = render(
                "missing-image",
                "![a](/nonexistent/spares/a.png)",
                WebRenderMode::Html,
            );
            assert!(result.unwrap_err().starts_with("pandoc exited"));
        }
    }

    #[test]
    fn test_escape_brackets() {
        use super::escape_brackets;
        assert_eq!(escape_brackets("a]b"), r"a\]b");
        assert_eq!(escape_brackets("a[b"), r"a\[b");
        // Matched, escaped and math brackets are kept
        assert_eq!(escape_brackets("[a] [[b]]"), "[a] [[b]]");
        assert_eq!(escape_brackets(r"a\]b"), r"a\]b");
        assert_eq!(escape_brackets("$[0,1)$ and ]"), r"$[0,1)$ and \]");
        assert_eq!(escape_brackets("]["), r"\]\[");
    }
}
