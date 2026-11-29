use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use generate_files::CardSide;
use generate_files::GenerateNoteFilesRequest;
use generate_files::RenderOutputType;
use image_occlusion::ConstructImageOcclusionType;
use image_occlusion::ImageOcclusionData;
use image_occlusion::ImageOcclusionMatch;

use crate::Error;
use crate::LibraryError;
use crate::ParserErrorKind;
use crate::adapters::SrsAdapter;
use crate::config::get_config_dir;
use crate::config::get_files_dir;
use crate::config::is_test_mode;
use crate::helpers::get_or_compile_regex;
use crate::model::CustomData;
use crate::model::LinkRelation;
use crate::model::NoteId;
use crate::platform::is_file;
use crate::platform::read_to_string;

pub mod audio;
pub mod card_tags;
mod cards;
pub(crate) mod cli;
mod clozes;
pub mod generate_files;
mod helpers;
pub(crate) mod image_occlusion;
pub(crate) mod impls;
pub mod media_paths;
mod notes;
mod render_reuse;
mod settings;
pub mod syntax;
pub mod tts;
pub mod typed_answer;

pub use cards::*;
pub use cli::CliBlockMatch;
pub use cli::CliData;
pub use clozes::*;
pub use helpers::*;
pub use image_occlusion::get_image_occlusion_rendered_directory;
#[cfg(target_family = "wasm")]
pub use image_occlusion::read_device_card;
/// The `markdown-language-tools` parser's readings, languages and dictionaries, for the server's
/// `/api/language-tools` and `spares language-tools`.
#[cfg(feature = "language-tools")]
pub use impls::markdown_language_tools as language_tools;
pub use notes::*;
pub use settings::*;

#[derive(Clone, Copy, Debug)]
pub enum ConstructFileDataType<'a> {
    Note,
    /// Card order
    Card(usize, &'a CardData, CardSide),
}

/// A link to another note, as [`Parseable::get_linked_notes_with_relations`] finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedNoteMatch {
    /// Where the link's text, the keyword it looks for, is in the note.
    pub range: Range<usize>,
    pub relation: LinkRelation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderOutputDirectoryType {
    Note,
    Card,
}

/// The templates a parser's files are made from, each a file in `<config dir>/<parser>/templates/`
/// ([`Parseable::template_filepath`]) with a `spares: body` comment where the note's text goes.
///
/// A template without a file is [`Parseable::default_template`], which isn't written to the
/// config directory, so a parser's default reaches every collection that hasn't changed it, and
/// reading a template never writes to the config. `spares parser template <parser> <type>` writes
/// a copy of the default to edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TemplateType {
    Note,
    /// The note template if it has no file
    Card,
    Export,
}

// These functions directly parse the data since each parser might have different regex capture groups, so that logic should be in the parser, not abstracted.
// There may be multiple parsers for the same file type. (Ex. Latex parser for math notes and a latex parser for chem notes). Thus, Parseable is a trait, not an enum.
pub trait Parseable: Send + Sync {
    /// This is used as a directory name, so only certain characters are valid. The preferred format is lower case with dashes.
    fn get_parser_name(&self) -> &str;

    /// The underlying built-in parser name. For built-in parsers this equals
    /// [`Self::get_parser_name`]; for [`VariantParser`] it returns the base parser's name.
    fn base_parser_name(&self) -> &str {
        self.get_parser_name()
    }

    fn get_notes_data(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        let start = self.construct_comment("spares: note start");
        let end = self.construct_comment("spares: note end");
        let regex_string = format!(
            "(?ms)(?<=\\A|\n){}(.*?)\n{}?",
            fancy_regex::escape(&start),
            fancy_regex::escape(&end)
        );
        let notes_regex = get_or_compile_regex(&regex_string).unwrap();
        let notes_data = notes_regex
            .captures_iter(data)
            .map(|c| c.unwrap())
            .filter(|c| c.get(1).is_some())
            .map(|c| c.get(1).map(|x| x.start()..x.end()).unwrap())
            .collect::<Vec<_>>();
        Ok(notes_data)
    }

    /// Where the text of each link to another note is in `data`, in order.
    fn get_linked_notes(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError>;

    /// [`Self::get_linked_notes`] with each link's [`LinkRelation`]. A parser whose links can't
    /// say which way they point makes every link a prerequisite. An error if a link names a
    /// relation that doesn't exist.
    fn get_linked_notes_with_relations(
        &self,
        data: &str,
    ) -> Result<Vec<LinkedNoteMatch>, LibraryError> {
        Ok(self
            .get_linked_notes(data)?
            .into_iter()
            .map(|range| LinkedNoteMatch {
                range,
                relation: LinkRelation::Prerequisite,
            })
            .collect())
    }

    fn get_embedded_keywords(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError>;

    fn get_settings(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError>;

    fn note_settings_keys(&self) -> NoteSettingsKeys {
        NoteSettingsKeys::default()
    }

    fn start_end_regex(&self) -> Arc<fancy_regex::Regex> {
        let start = self.construct_comment("spares: start");
        let end = self.construct_comment("spares: end");
        let regex_string = format!(
            "(?s)(?<=\\A|\n){}(.*?)\n{}?",
            fancy_regex::escape(&start),
            fancy_regex::escape(&end)
        );
        get_or_compile_regex(&regex_string).unwrap()
    }

    // Nested clozes make it so "data" can NOT be split into disjoint segment of NotePart::Data and NotePart::Cloze. This is because what a cloze really represents is that you want to see everything else *besides* what is in the cloze.
    fn get_clozes(&self, data: &str) -> Result<Vec<ClozeMatch>, LibraryError>;

    fn cloze_settings_keys(&self) -> ClozeSettingsKeys {
        ClozeSettingsKeys::default()
    }

    // By returning a prefix and suffix, we allow the `cloze_settings_string` to modify the
    // string both before and after the cloze's data. Typically, this is not needed since the
    // settings string is attached to either the start or end of the cloze. However, when
    // converting between parsers, the other delimiter will also likely change length. For example,
    // if converting from markdown's `{{[o:1]` and `}}` to latex's `\\begin{note}[o:1]` and `\\end{note}`,
    // the length of the delimiter increases even though both have their settings strings attached
    // to the starting delimiter.
    fn construct_cloze(&self, cloze_settings_string: &str) -> (String, String);

    fn construct_cloze_replacement(
        &self,
        cloze_replacement: &ClozeReplacement,
        side: CardSide,
        id: Option<&str>,
    ) -> String;

    /// `text`, an answer cloze's source with the delimiters of nested clozes removed, as it is
    /// expected to be typed, i.e. without markup. Whitespace is collapsed afterwards.
    fn typed_answer_text(&self, text: &str) -> String {
        text.to_string()
    }

    /// Other ways `text` may be typed and accepted, such as its readings (`たべる` for
    /// `食[た]べる`), without markup like [`Self::typed_answer_text`]. None by default.
    fn typed_answer_alternatives(&self, _text: &str) -> Vec<String> {
        Vec::new()
    }

    /// What rendering a note file reads of `contents`, e.g. for the back of a card whose back is
    /// its note. The file keeps its clozes as written, since notes are also exported as it, and the
    /// LaTeX and Typst templates say how they show. pandoc has no such template.
    fn note_render_source(&self, contents: String) -> String {
        contents
    }

    /// The links to audio files in `text` (see [`audio`]), in order.
    fn audio_refs(&self, _text: &str) -> Vec<audio::AudioRef> {
        Vec::new()
    }

    /// The parts of `text` that are never [spoken](tts), such as comments, code and math.
    fn unspoken_ranges(&self, _text: &str) -> Vec<Range<usize>> {
        Vec::new()
    }

    /// `text`, a part of a note to be [spoken](tts), without markup. Whitespace is collapsed
    /// afterwards.
    fn spoken_text(&self, text: &str) -> String {
        self.typed_answer_text(text)
    }

    fn construct_setting(&self, data: &str) -> String;

    fn construct_comment(&self, data: &str) -> String;

    fn extract_comment<'a>(&self, data: &'a str) -> &'a str;

    fn get_image_occlusions(&self, data: &str) -> Result<Vec<ImageOcclusionMatch>, LibraryError> {
        let start_comment = self.construct_comment("spares: image occlusion start");
        let end_comment = self.construct_comment("spares: image occlusion end");
        let start = fancy_regex::escape(&start_comment);
        let end = fancy_regex::escape(&end_comment);
        let regex_string = format!("(?s){}(.*?)\n{}?", start, end);
        let image_occlusion_regex = get_or_compile_regex(&regex_string).unwrap();
        let image_occlusions = image_occlusion_regex
            .find_iter(data)
            .map(|m| m.unwrap())
            .map(|m| m.start()..m.end())
            .zip(
                image_occlusion_regex
                    .captures_iter(data)
                    .map(|c| c.unwrap().get(1).map(|x| x.start()..x.end()).unwrap()),
            )
            .map(|(range, settings_range)| ImageOcclusionMatch {
                range,
                settings_range,
            })
            .collect::<Vec<_>>();
        Ok(image_occlusions)
    }

    // The original image filepath and clozes filepath can be passed back to `svgedit` to modify the card. Upon reimporting this card, the image occlusion file will be parsed again and the card file paths will be updated.
    fn construct_image_occlusion(
        &self,
        image_occlusion_data: &ImageOcclusionData,
        output_type: ConstructImageOcclusionType<'_>,
    ) -> String;

    /// Whether cards show an image occlusion as the original image with an SVG of the card's
    /// clozes over it, written into the card's source (see
    /// [`image_occlusion::image_occlusion_overlay`]), rather than as a PNG of both (see
    /// [`image_occlusion::get_image_occlusion_card_filepath`]). The original image is then the
    /// only file a card reads for it, shared by every card of the note, which matters to web
    /// clients that fetch the files a card reads to compile it themselves: each file costs them a
    /// request and a compile that fails for want of it. Only for parsers whose output can draw an
    /// SVG given in the source over another image.
    fn image_occlusion_overlays(&self) -> bool {
        false
    }

    /// Shows the image at `file_path`, an absolute path, where it is inserted into a note.
    fn construct_image(&self, file_path: &Path) -> String;

    /// Links to the audio clip at `file_path`, an absolute path, where it is inserted into a note,
    /// so it is found by [`Self::audio_refs`]. `None` if the parser has no audio clips.
    fn construct_audio(&self, _file_path: &Path) -> Option<String> {
        None
    }

    /// A link to the note with the keyword `keyword`, as [`Self::get_linked_notes`] finds it. `None`
    /// if the parser has no linked notes. Used for the examples of [`syntax::syntax_examples`].
    fn construct_linked_note(&self, _keyword: &str) -> Option<String> {
        None
    }

    /// `keyword` written in a note's text so it is also one of the note's keywords, as
    /// [`Self::get_embedded_keywords`] finds it. `None` if the parser has no embedded keywords.
    fn construct_keyword(&self, _keyword: &str) -> Option<String> {
        None
    }

    /// Find all `spares: cli start…end` blocks in `data`. Default impl uses
    /// the parser's comment syntax, so this works for any host parser.
    /// The canonical implementation lives in [`cli::get_cli_blocks`]; this
    /// trait method cannot delegate there directly (object-safety), so it
    /// shares the same cache and unterminated-block detection helpers.
    fn get_cli_blocks(&self, data: &str) -> Result<Vec<CliBlockMatch>, LibraryError> {
        let start = self.construct_comment("spares: cli start");
        let end = self.construct_comment("spares: cli end");
        let regex_string = cli::cli_block_regex_string(&start, &end);
        let cli_regex = get_or_compile_regex(&regex_string).map_err(|e| {
            LibraryError::Note(crate::NoteErrorKind::Other {
                description: e.to_string(),
            })
        })?;
        let mut blocks = Vec::new();
        for captures in cli_regex.captures_iter(data) {
            let captures = captures.map_err(|e| {
                LibraryError::Note(crate::NoteErrorKind::Other {
                    description: e.to_string(),
                })
            })?;
            let full = captures.get(0).ok_or_else(|| {
                LibraryError::Note(crate::NoteErrorKind::Other {
                    description: "cli block regex produced no full match".to_string(),
                })
            })?;
            let body = captures.get(1).ok_or_else(|| {
                LibraryError::Note(crate::NoteErrorKind::Other {
                    description: "cli block regex produced no body capture".to_string(),
                })
            })?;
            blocks.push(CliBlockMatch {
                range: full.start()..full.end(),
                body_range: body.start()..body.end(),
            });
        }
        cli::check_unterminated_blocks(
            data,
            &start,
            &blocks.iter().map(|b| b.range.clone()).collect::<Vec<_>>(),
        )?;
        Ok(blocks)
    }

    /// Build the textual form of a CLI block in `parser`'s comment syntax.
    /// Re-emit a CLI block in this parser's comment syntax. Symmetric to
    /// [`Self::construct_image_occlusion`]; used by `add_order_to_note_data`
    /// to round-trip note data through card assembly.
    ///
    /// **Round-trip hazard:** if `exec` contains a line that, after
    /// `construct_comment`, equals the `spares: cli end` comment marker
    /// (e.g. `<!--- spares: cli end --->` in markdown), re-parsing the
    /// output will truncate the block at that point. This is a known
    /// limitation; multi-line `exec` values should avoid such lines.
    fn construct_cli_block(&self, cli_data: &CliData) -> String {
        // Build TOML `exec = "..."` with proper escaping for basic strings.
        // Avoids `toml_edit::ser` which can fail on control characters
        // (U+0000..=U+001F) that are illegal in TOML basic strings.
        fn escape_toml_basic(s: &str) -> String {
            let mut out = String::with_capacity(s.len());
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '"' => out.push_str("\\\""),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    // c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
                    c if c.is_control() => {
                        let _ = write!(out, "\\u{:04X}", c as u32);
                    }
                    c => out.push(c),
                }
            }
            out
        }
        let exec_line = format!(r#"exec = "{}""#, escape_toml_basic(&cli_data.exec));
        let mut out = String::new();
        out.push_str(&self.construct_comment("spares: cli start"));
        out.push_str(&self.construct_comment(&exec_line));
        // A uid is always 12 hex characters, so it needs no escaping.
        if let Some(ref id) = cli_data.id {
            out.push_str(&self.construct_comment(&format!(r#"id = "{id}""#)));
        }
        out.push_str(&self.construct_comment("spares: cli end"));
        out
    }

    fn construct_file_data(
        &self,
        output_type: ConstructFileDataType,
        request: &GenerateNoteFilesRequest,
        note_import_action: &NoteImportAction,
        include_separator: bool,
    ) -> String;

    fn construct_full_file_data(
        &self,
        requests: &[(ConstructFileDataType, &GenerateNoteFilesRequest)],
        note_import_action: &NoteImportAction,
    ) -> String {
        assert!(!requests.is_empty());
        let first_request_construct_data_type = requests.first().unwrap().0;
        assert!(requests.iter().map(|x| x.0).all(|x| {
            match first_request_construct_data_type {
                ConstructFileDataType::Note => matches!(x, ConstructFileDataType::Note),
                ConstructFileDataType::Card(_, _, side) => match side {
                    CardSide::Front => {
                        matches!(x, ConstructFileDataType::Card(_, _, CardSide::Front))
                    }
                    CardSide::Back => {
                        matches!(x, ConstructFileDataType::Card(_, _, CardSide::Back))
                    }
                },
            }
        }));

        match requests.first().unwrap().0 {
            ConstructFileDataType::Note => {
                let mut result = vec![self.construct_comment("spares: start"), "\n".to_string()];
                for (i, (data_type, request)) in requests.iter().enumerate() {
                    result.push(self.construct_file_data(
                        *data_type,
                        request,
                        note_import_action,
                        // If it's not the last one, then include separator.
                        i != requests.len() - 1,
                    ));
                }
                result.extend(["\n".to_string(), self.construct_comment("spares: end")]);
                result.into_iter().collect::<String>()
            }
            ConstructFileDataType::Card(..) => requests
                .iter()
                .map(|(data_type, request)| {
                    self.construct_file_data(*data_type, request, note_import_action, false)
                })
                .collect::<String>(),
        }
    }

    /// Compiles the raw file `output_text_filepath` to `output_rendered_filepath`. Temporary files
    /// go next to the rendered file, named after it.
    fn render_file(
        &self,
        aux_dir: &Path,
        output_text_filepath: &Path,
        output_rendered_dir: &Path,
        output_rendered_filepath: &Path,
    ) -> Result<RenderedFile, Error>;

    fn file_extension(&self) -> &'static str;

    fn get_template_data(
        &self,
        template_type: TemplateType,
    ) -> Result<(String, String), std::io::Error> {
        let body_placeholder = self.construct_comment("spares: body");
        if is_test_mode() {
            return Ok((body_placeholder.clone(), body_placeholder));
        }
        let read_template = |template_type| -> Result<Option<String>, std::io::Error> {
            let path = self.template_filepath(template_type);
            is_file(&path).then(|| read_to_string(&path)).transpose()
        };
        let contents = match template_type {
            TemplateType::Note | TemplateType::Export => read_template(template_type)?,
            TemplateType::Card => match read_template(TemplateType::Card)? {
                Some(contents) => Some(contents),
                None => read_template(TemplateType::Note)?,
            },
        };
        Ok((
            contents.unwrap_or_else(|| self.default_template().to_string()),
            body_placeholder,
        ))
    }

    /// Where the template of `template_type` is, if the user has one (see [`TemplateType`]).
    fn template_filepath(&self, template_type: TemplateType) -> PathBuf {
        let name = match template_type {
            TemplateType::Note => "note_template",
            TemplateType::Card => "card_template",
            TemplateType::Export => "export_template",
        };
        let mut path = get_config_dir();
        path.push(self.get_parser_name());
        path.push("templates");
        path.push(format!("{name}.{}", self.file_extension()));
        path
    }

    /// The template of every type without a file (see [`TemplateType`]). Must contain the
    /// `spares: body` comment.
    fn default_template(&self) -> &'static str;

    /// Where rendered files go: the collection's files directory. It can be overridden for a
    /// specific parser, so it is in the trait.
    fn get_output_rendered_dir(&self, _output_type: RenderOutputDirectoryType) -> PathBuf {
        get_files_dir()
    }

    /// Whether web clients compile this parser's cards themselves from the raw source instead of
    /// displaying the rendered file. The files their sources need are shipped to the client from the
    /// [`RenderDependencies`] that [`Self::render_file`] returns, so such parsers must find them.
    fn renders_in_browser(&self) -> bool {
        false
    }

    /// Whether rendering also writes HTML for web clients next to each rendered file (see
    /// [`web_render_filepath`]), with [`Self::render_web_file`].
    fn has_web_render(&self) -> bool {
        false
    }

    /// Writes HTML for web clients to `output_web_filepath`, after [`Self::render_file`] wrote
    /// `output_rendered_filepath`, and adds the files it read to `dependencies`. Returns why web
    /// clients should show the rendered file instead, either since rendering failed or, in
    /// [`WebRenderMode::Auto`], since the HTML loses content.
    fn render_web_file(
        &self,
        _output_text_filepath: &Path,
        _output_rendered_filepath: &Path,
        _output_web_filepath: &Path,
        _mode: WebRenderMode,
        _dependencies: &mut RenderDependencies,
    ) -> Result<(), String> {
        Err(format!(
            "the {} parser has no web render",
            self.get_parser_name()
        ))
    }

    // This can be overridden for a specific parser, so it is in the trait.
    fn get_aux_dir(&self, output_type: RenderOutputType, _note_id: NoteId) -> PathBuf {
        let directory_output_type = match output_type {
            RenderOutputType::Note => RenderOutputDirectoryType::Note,
            RenderOutputType::Card(..) => RenderOutputDirectoryType::Card,
        };
        self.get_output_rendered_dir(directory_output_type)
    }

    // This is separated from the get_.*_dir functions since for syncing notes, cards are rendering in /tmp, where the file name is needed, but not the rest of the filepath.
    fn get_output_filename(&self, output_type: RenderOutputType, note_id: NoteId) -> String {
        match output_type {
            RenderOutputType::Note => {
                format!("{}.pdf", note_id.letters())
            }
            RenderOutputType::Card(card_order, side) => match side {
                CardSide::Front => {
                    format!("{}-{}-front.pdf", note_id.letters(), card_order)
                }
                CardSide::Back => {
                    format!("{}-{}-back.pdf", note_id.letters(), card_order)
                }
            },
        }
    }
}

pub fn construct_card_data(
    parser: &dyn Parseable,
    card_order: usize,
    card_data: &CardData,
    side: CardSide,
    note_id: NoteId,
) -> String {
    let card_id = cloze_tag_str(card_order);
    let mut id_injected = false;
    let mut image_occlusion_order: usize = 1;
    card_data
        .data
        .iter()
        .map(|p| match p {
            NotePart::ClozeData(d, cloze_replacement) => {
                let replacement = ClozeReplacement::parse(side, cloze_replacement, d);
                let id_opt = if !id_injected
                    && matches!(cloze_replacement, ClozeHiddenReplacement::ToAnswer { .. })
                {
                    id_injected = true;
                    Some(card_id.as_str())
                } else {
                    None
                };
                parser.construct_cloze_replacement(&replacement, side, id_opt)
            }
            NotePart::SurroundingData(d) => d.clone(),
            NotePart::ImageOcclusion {
                data,
                cloze_indices,
            } => {
                let image_occlusion = parser.construct_image_occlusion(
                    data,
                    ConstructImageOcclusionType::Card {
                        side,
                        note_id,
                        card_order,
                        image_occlusion_order,
                        cloze_indices,
                    },
                );
                image_occlusion_order += 1;
                image_occlusion
            }
            NotePart::Cli { .. } | NotePart::ClozeStart(_) | NotePart::ClozeEnd(_) => String::new(),
        })
        .collect::<String>()
}

pub fn validate_parser(parser: &dyn Parseable) -> Option<String> {
    // Ensure that the parser name only contains lowercase and dashes to make sure it is safe to use as a directory name.
    if parser
        .get_parser_name()
        .chars()
        .any(|c| !(c.is_ascii_lowercase() || c == '-'))
    {
        return Some("Invalid characters returned from `parser.get_parser_name()`. Only lowercase letters and dashes are allowed.".to_string());
    }
    None
}

pub fn get_all_parsers() -> Vec<fn() -> Box<dyn Parseable>> {
    // NOTE: Add parser here
    // Also run: `spares parser add --name="NAME"`
    let all_parsers: Vec<fn() -> Box<dyn Parseable>> = vec![
        || Box::new(impls::latex::LatexParserNote::new()),
        || Box::new(impls::markdown::MarkdownParser::new()),
        || Box::new(impls::typst::TypstParser::new()),
        #[cfg(feature = "language-tools")]
        || Box::new(impls::markdown_language_tools::MarkdownLanguageToolsParser::new()),
    ];
    all_parsers
}

/// Configuration stored in `parser.config` for a config-driven custom parser variant.
///
/// An empty object `{}` marks a built-in parser resolved by `name`. Setting `base` to a built-in
/// parser name (e.g. `"latex-note"`, `"typst"`, `"markdown"`) creates a custom variant with its
/// own template directory (`<config dir>/<name>/templates/`), output directories, and note folder
/// without recompiling spares. Unknown keys are preserved in JSON for forward compatibility.
#[derive(Clone, Debug, Default, serde::Deserialize, PartialEq, serde::Serialize)]
pub struct ParserVariantConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// Validates `config` for a parser row `name`. Must be a JSON object; if `base` is set, `name`
/// must be valid for directory names (lowercase ASCII letters and dashes) and `base` must name a
/// built-in parser.
pub fn validate_parser_config(
    name: &str,
    config: &serde_json::Value,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<ParserVariantConfig, Error> {
    if !config.is_object() {
        return Err(Error::Library(LibraryError::InvalidConfig(
            "parser `config` must be a JSON object".to_string(),
        )));
    }
    let parsed: ParserVariantConfig = serde_json::from_value(config.clone()).map_err(|e| {
        Error::Library(LibraryError::InvalidConfig(format!(
            "invalid parser `config`: {e}"
        )))
    })?;
    if let Some(base) = &parsed.base {
        if find_parser(name, all_parsers).is_ok() {
            return Err(Error::Library(LibraryError::InvalidConfig(format!(
                "built-in parser `{name}` cannot set `config.base`"
            ))));
        }
        if name.is_empty() || name.chars().any(|c| !(c.is_ascii_lowercase() || c == '-')) {
            return Err(Error::Library(LibraryError::InvalidConfig(format!(
                "invalid custom parser name `{name}`: use only lowercase ASCII letters and dashes"
            ))));
        }
        find_parser(base, all_parsers)?;
    }
    Ok(parsed)
}

/// A config-driven custom parser wrapping a built-in parser under a custom name.
pub struct VariantParser {
    name: String,
    inner: Box<dyn Parseable>,
}

impl VariantParser {
    pub fn new(name: String, inner: Box<dyn Parseable>) -> Self {
        Self { name, inner }
    }
}

impl Parseable for VariantParser {
    fn get_parser_name(&self) -> &str {
        &self.name
    }

    fn base_parser_name(&self) -> &str {
        self.inner.base_parser_name()
    }

    fn get_notes_data(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        self.inner.get_notes_data(data)
    }

    fn start_end_regex(&self) -> Arc<fancy_regex::Regex> {
        self.inner.start_end_regex()
    }

    fn get_linked_notes(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        self.inner.get_linked_notes(data)
    }

    fn get_linked_notes_with_relations(
        &self,
        data: &str,
    ) -> Result<Vec<LinkedNoteMatch>, LibraryError> {
        self.inner.get_linked_notes_with_relations(data)
    }

    fn get_embedded_keywords(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        self.inner.get_embedded_keywords(data)
    }

    fn get_settings(&self, data: &str) -> Result<Vec<Range<usize>>, LibraryError> {
        self.inner.get_settings(data)
    }

    fn note_settings_keys(&self) -> NoteSettingsKeys {
        self.inner.note_settings_keys()
    }

    fn get_clozes(&self, data: &str) -> Result<Vec<ClozeMatch>, LibraryError> {
        self.inner.get_clozes(data)
    }

    fn cloze_settings_keys(&self) -> ClozeSettingsKeys {
        self.inner.cloze_settings_keys()
    }

    fn construct_cloze(&self, cloze_settings_string: &str) -> (String, String) {
        self.inner.construct_cloze(cloze_settings_string)
    }

    fn construct_cloze_replacement(
        &self,
        cloze_replacement: &ClozeReplacement,
        side: CardSide,
        id: Option<&str>,
    ) -> String {
        self.inner
            .construct_cloze_replacement(cloze_replacement, side, id)
    }

    fn typed_answer_text(&self, text: &str) -> String {
        self.inner.typed_answer_text(text)
    }

    fn typed_answer_alternatives(&self, text: &str) -> Vec<String> {
        self.inner.typed_answer_alternatives(text)
    }

    fn note_render_source(&self, contents: String) -> String {
        self.inner.note_render_source(contents)
    }

    fn audio_refs(&self, text: &str) -> Vec<audio::AudioRef> {
        self.inner.audio_refs(text)
    }

    fn unspoken_ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.inner.unspoken_ranges(text)
    }

    fn spoken_text(&self, text: &str) -> String {
        self.inner.spoken_text(text)
    }

    fn construct_setting(&self, data: &str) -> String {
        self.inner.construct_setting(data)
    }

    fn construct_comment(&self, data: &str) -> String {
        self.inner.construct_comment(data)
    }

    fn extract_comment<'a>(&self, data: &'a str) -> &'a str {
        self.inner.extract_comment(data)
    }

    fn get_image_occlusions(&self, data: &str) -> Result<Vec<ImageOcclusionMatch>, LibraryError> {
        self.inner.get_image_occlusions(data)
    }

    fn construct_image_occlusion(
        &self,
        image_occlusion_data: &ImageOcclusionData,
        output_type: ConstructImageOcclusionType<'_>,
    ) -> String {
        self.inner
            .construct_image_occlusion(image_occlusion_data, output_type)
    }

    fn image_occlusion_overlays(&self) -> bool {
        self.inner.image_occlusion_overlays()
    }

    fn construct_image(&self, file_path: &Path) -> String {
        self.inner.construct_image(file_path)
    }

    fn construct_audio(&self, file_path: &Path) -> Option<String> {
        self.inner.construct_audio(file_path)
    }

    fn construct_linked_note(&self, keyword: &str) -> Option<String> {
        self.inner.construct_linked_note(keyword)
    }

    fn construct_keyword(&self, keyword: &str) -> Option<String> {
        self.inner.construct_keyword(keyword)
    }

    fn construct_file_data(
        &self,
        output_type: ConstructFileDataType,
        request: &GenerateNoteFilesRequest,
        note_import_action: &NoteImportAction,
        include_separator: bool,
    ) -> String {
        self.inner
            .construct_file_data(output_type, request, note_import_action, include_separator)
    }

    fn construct_full_file_data(
        &self,
        requests: &[(ConstructFileDataType, &GenerateNoteFilesRequest)],
        note_import_action: &NoteImportAction,
    ) -> String {
        self.inner
            .construct_full_file_data(requests, note_import_action)
    }

    fn render_file(
        &self,
        aux_dir: &Path,
        output_text_filepath: &Path,
        output_rendered_dir: &Path,
        output_rendered_filepath: &Path,
    ) -> Result<RenderedFile, Error> {
        self.inner.render_file(
            aux_dir,
            output_text_filepath,
            output_rendered_dir,
            output_rendered_filepath,
        )
    }

    fn file_extension(&self) -> &'static str {
        self.inner.file_extension()
    }

    fn default_template(&self) -> &'static str {
        self.inner.default_template()
    }

    fn get_output_rendered_dir(&self, output_type: RenderOutputDirectoryType) -> PathBuf {
        self.inner.get_output_rendered_dir(output_type)
    }

    fn renders_in_browser(&self) -> bool {
        self.inner.renders_in_browser()
    }

    fn has_web_render(&self) -> bool {
        self.inner.has_web_render()
    }

    fn render_web_file(
        &self,
        output_text_filepath: &Path,
        output_rendered_filepath: &Path,
        output_web_filepath: &Path,
        mode: WebRenderMode,
        dependencies: &mut RenderDependencies,
    ) -> Result<(), String> {
        self.inner.render_web_file(
            output_text_filepath,
            output_rendered_filepath,
            output_web_filepath,
            mode,
            dependencies,
        )
    }

    fn get_aux_dir(&self, output_type: RenderOutputType, note_id: NoteId) -> PathBuf {
        self.inner.get_aux_dir(output_type, note_id)
    }

    fn get_output_filename(&self, output_type: RenderOutputType, note_id: NoteId) -> String {
        self.inner.get_output_filename(output_type, note_id)
    }
}

/// The names of the built-in parsers spares ships with.
pub fn parser_names() -> Vec<String> {
    get_all_parsers()
        .iter()
        .map(|parser| parser().get_parser_name().to_string())
        .collect()
}

/// Loads all custom parser variants (`name -> base`) from the database and refreshes the current
/// collection's variant cache.
pub async fn load_parser_variants(
    db: &sqlx::SqlitePool,
) -> Result<std::collections::HashMap<String, String>, Error> {
    let rows: Vec<crate::model::Parser> = sqlx::query_as("SELECT id, name, config FROM parser")
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let mut map = std::collections::HashMap::new();
    for row in rows {
        if let Ok(cfg) = serde_json::from_value::<ParserVariantConfig>(row.config)
            && let Some(base) = cfg.base
        {
            map.insert(row.name, base);
        }
    }
    if let Some(collection) = crate::collection::current() {
        collection.state.set_parser_variants(map.clone());
    }
    Ok(map)
}

/// Resolves a parser name using built-in parsers first and `variants` (`name -> base`) second.
pub fn resolve_parser_with_variants<S: std::hash::BuildHasher>(
    name: &str,
    variants: &std::collections::HashMap<String, String, S>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    if let Ok(parser) = find_parser(name, all_parsers) {
        return Ok(parser);
    }
    if let Some(base) = variants.get(name) {
        let inner = find_parser(base, all_parsers)?;
        return Ok(Box::new(VariantParser::new(name.to_string(), inner)));
    }
    Err(Error::Library(LibraryError::Parser(
        ParserErrorKind::NotFound(name.to_string()),
    )))
}

/// Resolves `name` using built-in parsers first and the current collection's cached custom parser
/// variants second (for synchronous helpers without a DB handle).
pub fn find_parser_cached(
    name: &str,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    if let Ok(parser) = find_parser(name, all_parsers) {
        return Ok(parser);
    }
    if let Some(collection) = crate::collection::current() {
        let variants = collection.state.parser_variants();
        if let Some(base) = variants.get(name) {
            let inner = find_parser(base, all_parsers)?;
            return Ok(Box::new(VariantParser::new(name.to_string(), inner)));
        }
    }
    Err(Error::Library(LibraryError::Parser(
        ParserErrorKind::NotFound(name.to_string()),
    )))
}

/// Resolves a database [`crate::model::Parser`] row into a [`Parseable`], supporting both built-in
/// parsers and config-driven custom variants (`config.base`).
pub fn resolve_parser(
    parser: &crate::model::Parser,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    let config = validate_parser_config(&parser.name, &parser.config, all_parsers)?;
    if let Some(base) = config.base {
        let inner = find_parser(&base, all_parsers)?;
        if let Some(collection) = crate::collection::current() {
            collection
                .state
                .register_parser_variant(&parser.name, Some(&base));
        }
        return Ok(Box::new(VariantParser::new(parser.name.clone(), inner)));
    }
    find_parser(&parser.name, all_parsers)
}

/// Resolves `parser_name`, checking built-in parsers first and falling back to the `parser` table
/// for config-driven custom parser variants.
pub async fn find_parser_in_db(
    db: &sqlx::SqlitePool,
    parser_name: &str,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    if let Ok(parser) = find_parser(parser_name, all_parsers) {
        return Ok(parser);
    }
    let row: Option<crate::model::Parser> =
        sqlx::query_as("SELECT id, name, config FROM parser WHERE name = ?")
            .bind(parser_name)
            .fetch_optional(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    let Some(row) = row else {
        return Err(Error::Library(LibraryError::Parser(
            ParserErrorKind::NotFound(parser_name.to_string()),
        )));
    };
    resolve_parser(&row, all_parsers)
}

/// Resolves a parser row by `parser_id` from the database.
pub async fn find_parser_by_id(
    db: &sqlx::SqlitePool,
    parser_id: i64,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
    find_parser_on(&mut conn, parser_id, all_parsers).await
}

/// Resolves a parser row by `parser_id` on an existing SQLite connection/transaction.
pub async fn find_parser_on(
    conn: &mut sqlx::SqliteConnection,
    parser_id: i64,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    let row: crate::model::Parser =
        sqlx::query_as("SELECT id, name, config FROM parser WHERE id = ?")
            .bind(parser_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    resolve_parser(&row, all_parsers)
}

pub fn find_parser(
    parser_str: &str,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<Box<dyn Parseable>, Error> {
    let matching_parsers = all_parsers
        .iter()
        .filter(|p| parser_str == p().get_parser_name())
        .collect::<Vec<_>>();
    if matching_parsers.is_empty() {
        return Err(Error::Library(LibraryError::Parser(
            ParserErrorKind::NotFound(parser_str.to_string()),
        )));
    }
    if matching_parsers.len() > 1 {
        return Err(Error::Library(LibraryError::Parser(
            ParserErrorKind::NotFound(parser_str.to_string()),
        )));
    }
    Ok(matching_parsers[0]())
}

/// The raw file of note `note_id`, which a link of a `parser` note points at: in the directory and
/// with the extension of `linked_parser_name`, the linked note's parser, which can be another
/// than `parser`. `parser`'s when it isn't known.
pub fn linked_note_raw_path(
    parser: &dyn Parseable,
    linked_parser_name: Option<&str>,
    note_id: NoteId,
) -> PathBuf {
    let linked_parser =
        linked_parser_name.and_then(|name| find_parser_cached(name, &get_all_parsers()).ok());
    let parser = linked_parser.as_deref().unwrap_or(parser);
    let mut path = get_output_raw_dir(parser.get_parser_name(), RenderOutputType::Note, None);
    path.push(parser.get_output_filename(RenderOutputType::Note, note_id));
    path.set_extension(parser.file_extension());
    path
}

#[cfg(test)]
mod tests {
    use itertools::Itertools;

    use super::*;
    use crate::parsers::card_tags::CardTagsByOrder;

    #[test]
    fn test_parsers_validation() {
        let all_parsers = get_all_parsers();
        assert!(!all_parsers.is_empty(), "no parsers registered");
        let mut all_parser_names = Vec::new();
        for parser_fn in all_parsers {
            let parser = parser_fn();
            all_parser_names.push(parser.get_parser_name().to_string());
            assert!(validate_parser(parser.as_ref()).is_none());
        }
        assert_eq!(
            all_parser_names.len(),
            all_parser_names.iter().unique().count()
        );
    }
    /// A note written to be added has no id, so importing it adds a note, as a note written to be
    /// updated imports as an update of its own note (see `spares note export --without-ids`).
    #[test]
    fn test_construct_file_data_round_trips_action() {
        let adapter = crate::adapters::get_adapter_from_string("spares").unwrap();
        let note_id: crate::model::NoteId = "aak".parse().unwrap();
        let request = GenerateNoteFilesRequest {
            note_id,
            keywords: vec!["k".to_string()],
            tags: vec!["t".to_string()],
            linked_notes: None,
            note_data: "a".to_string(),
            custom_data: CustomData::default(),
            card_tags: CardTagsByOrder::new(),
        };
        for parser_fn in get_all_parsers() {
            let parser = parser_fn();
            let name = parser.get_parser_name();
            for action in [NoteImportAction::Add, NoteImportAction::Update(note_id)] {
                let data = parser
                    .construct_full_file_data(&[(ConstructFileDataType::Note, &request)], &action);
                assert_eq!(
                    data.contains("note-id"),
                    action != NoteImportAction::Add,
                    "{name}: {data}"
                );
                let notes =
                    get_notes(parser.as_ref(), None, &data, adapter.as_ref(), false, None).unwrap();
                assert_eq!(notes.len(), 1, "{name}: {data}");
                let (settings, _) = &notes[0];
                // Only the settings matter here: LaTeX reads a note without clozes as an error.
                let settings_errors = settings
                    .errors_and_warnings
                    .iter()
                    .filter(|e| matches!(e, crate::LibraryError::Note(_)))
                    .collect::<Vec<_>>();
                assert!(
                    settings_errors.is_empty(),
                    "{name}: {settings_errors:?}\n{data}"
                );
                assert_eq!(settings.action, action, "{name}: {data}");
                assert_eq!(settings.tags, ["t"], "{name}: {data}");
                assert_eq!(settings.keywords, ["k"], "{name}: {data}");
            }
        }
    }

    /// A card's file leaves out its note's id, keywords and tags, which are shown beside it, so
    /// changing them doesn't make the card render again.
    #[test]
    fn test_card_file_data_leaves_out_note_settings() {
        let note_id: crate::model::NoteId = "aak".parse().unwrap();
        let card = CardData {
            order: Some(1),
            previous_order: None,
            grouping: ClozeGrouping::Custom("1".to_string()),
            is_suspended: None,
            front_conceal: FrontConceal::OnlyGrouping,
            back_reveal: BackReveal::FullNote,
            back_emphasis: false,
            back_type: BackType::NoteFilePath,
            type_answer: None,
            inherit: None,
            cloze_uid: None,
            tags: None,
            data: vec![NotePart::SurroundingData("front text".to_string())],
        };
        let request = |keywords: &[&str], tags: &[&str]| GenerateNoteFilesRequest {
            note_id,
            keywords: keywords.iter().map(ToString::to_string).collect(),
            tags: tags.iter().map(ToString::to_string).collect(),
            linked_notes: None,
            note_data: "front text".to_string(),
            custom_data: CustomData::default(),
            card_tags: CardTagsByOrder::new(),
        };
        let before = request(&["first keyword"], &["first tag"]);
        let after = request(&["other keyword"], &["other tag", "second tag"]);
        for parser_fn in get_all_parsers() {
            let parser = parser_fn();
            let name = parser.get_parser_name();
            for side in [CardSide::Front, CardSide::Back] {
                let data = |request| {
                    parser.construct_full_file_data(
                        &[(ConstructFileDataType::Card(1, &card, side), request)],
                        &NoteImportAction::Update(note_id),
                    )
                };
                let data_before = data(&before);
                assert!(data_before.contains("front text"), "{name}: {data_before}");
                for left_out in ["note-id", "aak", "keyword", "tag"] {
                    assert!(!data_before.contains(left_out), "{name}: {data_before}");
                }
                assert_eq!(data_before, data(&after), "{name}");
            }
        }
    }

    #[test]
    fn variant_parser_delegates_aux_dir_markers_and_rejects_builtin_shadowing() {
        let all = get_all_parsers();
        let note_id: NoteId = "aak".parse().unwrap();

        // Built-in parser name cannot set `config.base`
        let err = validate_parser_config(
            "markdown",
            &serde_json::json!({ "base": "typst" }),
            &all,
        )
        .unwrap_err();
        assert!(err.to_string().contains("built-in"), "{err}");

        // LaTeX variant delegates `get_aux_dir` and `base_parser_name`
        let latex_base = find_parser("latex-note", &all).unwrap();
        let latex_variant = VariantParser::new("latex-math".to_string(), find_parser("latex-note", &all).unwrap());
        assert_eq!(latex_variant.get_parser_name(), "latex-math");
        assert_eq!(latex_variant.base_parser_name(), "latex-note");
        assert_eq!(
            latex_variant.get_aux_dir(RenderOutputType::Note, note_id),
            latex_base.get_aux_dir(RenderOutputType::Note, note_id)
        );

        // Language-tools variant delegates `start_end_regex`
        #[cfg(feature = "language-tools")]
        {
            let lt_base = find_parser("markdown-language-tools", &all).unwrap();
            let lt_variant = VariantParser::new(
                "jp-vocab".to_string(),
                find_parser("markdown-language-tools", &all).unwrap(),
            );
            assert_eq!(lt_variant.base_parser_name(), "markdown-language-tools");
            assert_eq!(
                lt_variant.start_end_regex().as_str(),
                lt_base.start_end_regex().as_str()
            );
        }
    }
}
