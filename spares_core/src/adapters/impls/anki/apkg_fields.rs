//! An Anki field, which is HTML with Anki's own markup in it, as the Markdown of a spares note:
//! what Anki shows, shown the same by spares.
//!
//! ## What a field holds
//!
//! - HTML, of which the formatting Markdown has (bold, italics, code, sub- and superscripts,
//!   links, lists, line breaks) is kept and the rest dropped, keeping its text.
//! - `<img src="...">` and `[sound:...]`, the package's media, which [`FieldContext::media`]
//!   stores and names.
//! - Math: `\(...\)` and `\[...\]` (`MathJax`) and `[$]...[/$]` and `[$$]...[/$$]` (Anki's LaTeX)
//!   become `$...$` and `$$...$$`; `[latex]...[/latex]` is kept as LaTeX.
//! - In a cloze note type's field, clozes: `{{c1::answer}}` and `{{c1::answer::hint}}`, which may
//!   be nested, repeat a number, and be inside math.
//!
//! ## What spares needs differently
//!
//! - Text is text: Anki shows `*`, `$`, `<b>` written as `&lt;b&gt;`, and `{{` as they are, where
//!   Markdown and spares would read markup into them, so they are escaped.
//! - A card's clozes: Anki's `c1` written twice is one card, so both clozes are in one grouping
//!   (`g:1`), with the card's order (`o:`) on the first.
//! - spares doesn't find clozes inside math, so math with a cloze inside is split around it:
//!   `\(a + {{c1::b}}\)` is `$a +${{[o:1] $b$ }}`. Display math is split the same, as inline math
//!   in display style. If a piece would leave a brace open (`\frac{1}{ {{c1::2}} }`), the whole
//!   math is one cloze instead, of the first cloze's card, and the clozes after it in the math
//!   have no card of their own (see [`Converted::merged`]).
//!
//! Anki ends a cloze at the first `}}` even inside math (`{{c1::\frac{1}{2}}}` ends after `{2`),
//! which Anki's manual says to avoid with a space. Here a `}}` inside math that a cloze encloses
//! is the math's, so such a cloze ends where its author meant.

use std::fmt::Write as _;

use crate::helpers::get_or_compile_regex;
use crate::parsers::tts::TtsSetting;
use crate::sync::media::MediaKind;

/// What a field needs from the import
pub(super) trait FieldContext {
    /// The path to link to for the package's media file `name`, stored as `kind`, if it is in the
    /// package and could be stored. Its warning says why not.
    fn media(&mut self, kind: MediaKind, name: &str) -> Option<String>;
    /// Adds a warning to the import's
    fn warn(&mut self, warning: String);
}

/// A field as Markdown
#[derive(Debug, Default, PartialEq)]
pub(super) struct Converted {
    pub(super) text: String,
    pub(super) tts: Vec<TtsSetting>,
    /// The numbers of its clozes that have a card, in the order they first appear
    pub(super) cloze_numbers: Vec<u32>,
    /// Numbers whose clozes were merged into another's, so they have no card of their own
    pub(super) merged: Vec<u32>,
}

/// `raw`, a field of an Anki note, as Markdown. With `clozes`, Anki's clozes in it become spares'.
pub(super) fn field_to_markdown(
    raw: &str,
    clozes: bool,
    context: &mut dyn FieldContext,
) -> Converted {
    let (text, tts, _) = super::utils::take_anki_tts(raw);
    let mut markup = Markup::default();
    let text = html_to_text(&text, &mut markup, context);
    let nodes = Parser {
        s: &text,
        pos: 0,
        clozes,
    }
    .nodes(false);
    let mut numbers = Vec::new();
    count_numbers(&nodes, &mut numbers);
    let mut emitter = Emitter {
        markup: &markup,
        counts: numbers,
        seen: Vec::new(),
        merged: Vec::new(),
        out: String::new(),
    };
    emitter.nodes(&nodes);
    let text = tidy_lines(&emitter.out);
    // A number merged in math may have a cloze of its own elsewhere, and so a card
    let merged = emitter
        .merged
        .iter()
        .copied()
        .filter(|number| !emitter.seen.contains(number))
        .collect();
    Converted {
        text,
        tts,
        cloze_numbers: emitter.seen,
        merged,
    }
}

/// Markdown written for the field's HTML and media, kept out of the text until it is written so
/// it isn't escaped. A piece is `MARK_START`, its index, `MARK_END` in the text.
#[derive(Default)]
struct Markup {
    pieces: Vec<String>,
}

const MARK_START: char = '\u{E000}';
const MARK_END: char = '\u{E001}';

impl Markup {
    fn add(&mut self, markdown: impl Into<String>) -> String {
        self.pieces.push(markdown.into());
        format!("{MARK_START}{}{MARK_END}", self.pieces.len() - 1)
    }

    /// The text of a mark at the start of `s`, and its length
    fn at<'a>(&'a self, s: &str) -> Option<(&'a str, usize)> {
        let rest = s.strip_prefix(MARK_START)?;
        let end = rest.find(MARK_END)?;
        let index: usize = rest[..end].parse().ok()?;
        Some((
            self.pieces.get(index)?,
            MARK_START.len_utf8() + end + MARK_END.len_utf8(),
        ))
    }

    /// `s` with its marks as their Markdown
    fn expand(&self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(start) = rest.find(MARK_START) {
            out.push_str(&rest[..start]);
            match self.at(&rest[start..]) {
                Some((piece, len)) => {
                    out.push_str(piece);
                    rest = &rest[start + len..];
                }
                None => {
                    rest = &rest[start + MARK_START.len_utf8()..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// `s` without its marks of the Markdown `open` or `close`
    fn without(&self, s: &str, open: &str, close: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(start) = rest.find(MARK_START) {
            out.push_str(&rest[..start]);
            let after = &rest[start..];
            if let Some((piece, len)) = self.at(after) {
                if piece != open && piece != close {
                    out.push_str(&after[..len]);
                }
                rest = &after[len..];
            } else {
                out.push(MARK_START);
                rest = &after[MARK_START.len_utf8()..];
            }
        }
        out.push_str(rest);
        out
    }

    /// `s` without its marks
    fn strip(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut in_mark = false;
        for c in s.chars() {
            match c {
                MARK_START => in_mark = true,
                MARK_END => in_mark = false,
                c if !in_mark => out.push(c),
                _ => {}
            }
        }
        out
    }
}

pub(super) fn decode_html_entities(input: &str) -> String {
    let mut s = input
        .replace("&nbsp;", " ")
        .replace('\u{a0}', " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    // Numeric entities like `&#123;` or `&#x1F600;` before `&amp;`, so `&amp;#39;` stays literal
    let num_re = get_or_compile_regex(r"&#(?:x([0-9a-fA-F]+)|([0-9]+));").unwrap();
    s = num_re
        .replace_all(&s, |caps: &fancy_regex::Captures<'_, str>| {
            let code = caps
                .get(1)
                .and_then(|m| u32::from_str_radix(m.as_str(), 16).ok())
                .or_else(|| caps.get(2).and_then(|m| m.as_str().parse::<u32>().ok()));
            code.and_then(char::from_u32)
                .filter(|c| *c != MARK_START && *c != MARK_END)
                .map_or_else(|| caps[0].to_string(), |c| c.to_string())
        })
        .into_owned();
    s.replace("&amp;", "&")
}

/// The name of a media file in an attribute or `[sound:...]`: HTML-decoded. Anki's editor writes
/// names as they are, but some add-ons and older versions percent-encode them, which
/// [`MediaStore`](super::apkg) tries next.
fn media_name(raw: &str) -> String {
    decode_html_entities(raw.trim())
}

/// The field's HTML as text, with the Markdown of its formatting and media as marks, and its
/// lines as Markdown's: list items on lines of their own, other lines as paragraphs.
#[expect(clippy::too_many_lines, reason = "one pass per kind of HTML, in order")]
fn html_to_text(html: &str, markup: &mut Markup, context: &mut dyn FieldContext) -> String {
    // Marks are this module's own
    let mut text: String = html
        .chars()
        .filter(|c| *c != MARK_START && *c != MARK_END)
        .collect();

    let img_re = get_or_compile_regex(
        r#"(?i)<img\b[^>]*?\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>"#,
    )
    .unwrap();
    text = img_re
        .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
            let src = caps
                .get(1)
                .or_else(|| caps.get(2))
                .or_else(|| caps.get(3))
                .map_or("", |m| m.as_str());
            let src = media_name(src);
            let remote = src.contains("://") || src.starts_with("data:");
            let target = if remote {
                Some(src.clone())
            } else {
                context.media(MediaKind::Image, &src)
            };
            match target {
                Some(path) => markup.add(format!("![]({})", markdown_url(&path))),
                // Its warning says it is missing; the name keeps what it showed
                None => markup.add(format!("![{}]()", escape_text(&src))),
            }
        })
        .into_owned();

    let sound_re = get_or_compile_regex(r"\[sound:([^\]]+)\]").unwrap();
    text = sound_re
        .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
            let name = media_name(&caps[1]);
            match context.media(MediaKind::Audio, &name) {
                Some(path) => {
                    markup.add(format!("[{}]({})", escape_text(&name), markdown_url(&path)))
                }
                None => String::new(),
            }
        })
        .into_owned();

    // Formatting, inside out. Spaces at the edges go outside, where Markdown needs them.
    let pair = |text: &str, tags: &str, open: &str, close: &str, markup: &mut Markup| -> String {
        // The innermost first: one with no other of its tags inside
        let re = get_or_compile_regex(&format!(
            r"(?is)<(?:{tags})\b[^>]*>((?:(?!<(?:{tags})\b)[\s\S])*?)</(?:{tags})\s*>"
        ))
        .unwrap();
        let mut text = text.to_string();
        // Then the ones around it (`<b>a <b>b</b></b>`), whose inner marks of the same
        // formatting go, as it is the same
        for _ in 0..8 {
            let replaced = re
                .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
                    let inner = markup.without(&caps[1], open, close);
                    let inner = inner.as_str();
                    let trimmed = inner.trim();
                    if Markup::strip(trimmed).trim().is_empty() {
                        return inner.to_string();
                    }
                    let lead = &inner[..inner.len() - inner.trim_start().len()];
                    let trail = &inner[inner.trim_end().len()..];
                    format!(
                        "{lead}{}{trimmed}{}{trail}",
                        markup.add(open),
                        markup.add(close)
                    )
                })
                .into_owned();
            if replaced == text {
                break;
            }
            text = replaced;
        }
        text
    };
    text = pair(&text, "b|strong", "**", "**", markup);
    text = pair(&text, "i|em", "*", "*", markup);
    text = pair(&text, "sub", "~", "~", markup);
    text = pair(&text, "sup", "^", "^", markup);
    let code_re = get_or_compile_regex(r"(?is)<code\b[^>]*>(.*?)</code\s*>").unwrap();
    text = code_re
        .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
            let tag_re = get_or_compile_regex(r"(?s)</?[a-zA-Z][^>]*>").unwrap();
            let code = decode_html_entities(&tag_re.replace_all(&caps[1], ""));
            if code.contains('`') || code.contains('\n') || code.trim().is_empty() {
                caps[1].to_string()
            } else {
                markup.add(format!("`{code}`"))
            }
        })
        .into_owned();
    let link_re = get_or_compile_regex(
        r#"(?is)<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)')[^>]*>(.*?)</a\s*>"#,
    )
    .unwrap();
    text = link_re
        .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
            let href = decode_html_entities(
                caps.get(1)
                    .or_else(|| caps.get(2))
                    .map_or("", |m| m.as_str()),
            );
            let inner = &caps[3];
            if href.trim().is_empty() || Markup::strip(inner).trim().is_empty() {
                return inner.to_string();
            }
            format!(
                "{}{inner}{}",
                markup.add("["),
                markup.add(format!("]({})", markdown_url(&href)))
            )
        })
        .into_owned();

    // Structure: lines, and list items with the list they are in
    let tag_re = get_or_compile_regex(r"(?s)<(/?)([a-zA-Z][a-zA-Z0-9]*)\b[^>]*?(/?)>").unwrap();
    let mut out = String::with_capacity(text.len());
    let mut lists: Vec<bool> = Vec::new();
    let mut at = 0;
    for caps in tag_re.captures_iter(text.as_str()).filter_map(Result::ok) {
        let whole = caps.get(0).unwrap();
        out.push_str(&text[at..whole.start()]);
        at = whole.end();
        let closing = !caps[1].is_empty();
        let name = caps[2].to_ascii_lowercase();
        match (name.as_str(), closing) {
            (
                "br" | "div" | "p" | "tr" | "table" | "blockquote" | "h1" | "h2" | "h3" | "h4"
                | "h5" | "h6" | "pre",
                _,
            )
            | ("li", true) => out.push('\n'),
            ("hr", _) => {
                out.push('\n');
                out.push_str(&markup.add("---"));
                out.push('\n');
            }
            ("ul", false) => {
                lists.push(false);
                out.push('\n');
            }
            ("ol", false) => {
                lists.push(true);
                out.push('\n');
            }
            ("ul" | "ol", true) => {
                lists.pop();
                out.push('\n');
            }
            ("li", false) => {
                let depth = lists.len().saturating_sub(1);
                let bullet = if lists.last() == Some(&true) {
                    "1. "
                } else {
                    "- "
                };
                out.push('\n');
                out.push_str(&markup.add(format!("{}{bullet}", "    ".repeat(depth))));
            }
            ("td" | "th", true) => out.push(' '),
            _ => {}
        }
    }
    out.push_str(&text[at..]);
    decode_html_entities(&out)
}

/// `url` as the target of a Markdown link or image: in `<...>` if it has spaces or parentheses
fn markdown_url(url: &str) -> String {
    if url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

/// Lines joined as Markdown: list items on consecutive lines, other lines as paragraphs, and
/// no blank lines at the ends
fn tidy_lines(text: &str) -> String {
    let is_item = |line: &str| {
        let line = line.trim_start();
        line.starts_with("- ")
            || line
                .split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push_str(if is_item(lines[i - 1]) && is_item(line) {
                "\n"
            } else {
                "\n\n"
            });
        }
        // Indentation is a code block in Markdown, except a nested list item's
        if is_item(line) {
            out.push_str(line);
        } else {
            out.push_str(line.trim_start());
        }
    }
    out
}

/// Text escaped so that Markdown and spares show it as it is (see the module docs). Marks are
/// kept as they are.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let chars: Vec<char> = text.chars().collect();
    let mut in_mark = false;
    let mut line_start = true;
    for (i, &c) in chars.iter().enumerate() {
        if c == MARK_START {
            in_mark = true;
        }
        if in_mark {
            out.push(c);
            if c == MARK_END {
                in_mark = false;
                line_start = false;
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let escape = match c {
            // Markup, and a link's brackets: `[text](...)`, `[text][li:...]`
            '\\' | '`' | '*' | '$' | '<' | '~' | '^' | '[' | ']' => true,
            // `snake_case` is safe, but `_emphasis_` isn't
            '_' => {
                !prev.is_some_and(char::is_alphanumeric) || !next.is_some_and(char::is_alphanumeric)
            }
            // A cloze's delimiters
            '{' => next == Some('{'),
            '}' => next == Some('}'),
            // An HTML entity
            '&' => {
                chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric() || **c == '#')
                    .count()
                    > 0
                    && chars[i + 1..]
                        .iter()
                        .find(|c| !(c.is_ascii_alphanumeric() || **c == '#'))
                        == Some(&';')
            }
            // A heading, a quote or a list at the start of a line
            '#' | '>' | '+' | '-' if line_start => {
                c != '-' && c != '+' || next.is_none_or(char::is_whitespace)
            }
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(c);
        if c == '\n' {
            line_start = true;
        } else if !(line_start && c == ' ') {
            line_start = false;
        }
    }
    out
}

#[derive(Debug, PartialEq)]
enum Node {
    Text(String),
    Math {
        display: bool,
        parts: Vec<MathPart>,
    },
    /// `[latex]...[/latex]`
    Latex(String),
    Cloze {
        number: u32,
        body: Vec<Node>,
        hint: Option<String>,
    },
}

#[derive(Debug, PartialEq)]
enum MathPart {
    Tex(String),
    Cloze {
        number: u32,
        body: Vec<MathPart>,
        hint: Option<String>,
    },
}

/// Math delimiters: (open, close, display)
const MATH: [(&str, &str, bool); 4] = [
    (r"\(", r"\)", false),
    (r"\[", r"\]", true),
    ("[$$]", "[/$$]", true),
    ("[$]", "[/$]", false),
];

struct Parser<'a> {
    s: &'a str,
    pos: usize,
    clozes: bool,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.s[self.pos..]
    }

    /// The number of a cloze starting here, and the length of `{{cN::`
    fn cloze_start(&self) -> Option<(u32, usize)> {
        if !self.clozes {
            return None;
        }
        let rest = self.rest().strip_prefix("{{c")?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let number: u32 = rest[..digits].parse().ok()?;
        (number > 0 && rest[digits..].starts_with("::")).then_some((number, 3 + digits + 2))
    }

    fn advance_char(&mut self) -> char {
        let c = self.rest().chars().next().unwrap();
        self.pos += c.len_utf8();
        c
    }

    /// Nodes until the end, or in a cloze's answer until its `::` or `}}`, which are left
    fn nodes(&mut self, in_cloze: bool) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut text = String::new();
        let flush = |text: &mut String, nodes: &mut Vec<Node>| {
            if !text.is_empty() {
                nodes.push(Node::Text(std::mem::take(text)));
            }
        };
        while self.pos < self.s.len() {
            if in_cloze && (self.rest().starts_with("}}") || self.rest().starts_with("::")) {
                break;
            }
            if let Some((number, len)) = self.cloze_start() {
                let start = self.pos;
                self.pos += len;
                if let Some((body, hint)) = self.cloze_rest(|p| p.nodes(true)) {
                    flush(&mut text, &mut nodes);
                    nodes.push(Node::Cloze { number, body, hint });
                    continue;
                }
                // Never closed: text
                self.pos = start;
                text.push_str(&self.s[start..start + len]);
                self.pos += len;
                continue;
            }
            if let Some(&(open, close, display)) = MATH
                .iter()
                .find(|(open, _, _)| self.rest().starts_with(open))
            {
                let start = self.pos;
                self.pos += open.len();
                if let Some(parts) = self.math_parts(close, false) {
                    self.pos += close.len();
                    flush(&mut text, &mut nodes);
                    nodes.push(Node::Math { display, parts });
                    continue;
                }
                self.pos = start;
                text.push_str(open);
                self.pos += open.len();
                continue;
            }
            if self.rest().starts_with("[latex]")
                && let Some(end) = self.rest().find("[/latex]")
            {
                flush(&mut text, &mut nodes);
                nodes.push(Node::Latex(self.rest()["[latex]".len()..end].to_string()));
                self.pos += end + "[/latex]".len();
                continue;
            }
            text.push(self.advance_char());
        }
        flush(&mut text, &mut nodes);
        nodes
    }

    /// After a cloze's `{{cN::`: its answer by `answer`, then its hint if any and the `}}` it
    /// ends with. `None` if it doesn't end.
    fn cloze_rest<T>(
        &mut self,
        answer: impl FnOnce(&mut Self) -> T,
    ) -> Option<(T, Option<String>)> {
        let body = answer(self);
        let hint = if self.rest().starts_with("::") {
            self.pos += 2;
            let end = self.rest().find("}}")?;
            let hint = self.rest()[..end].to_string();
            self.pos += end;
            Some(hint)
        } else {
            None
        };
        if !self.rest().starts_with("}}") {
            return None;
        }
        self.pos += 2;
        Some((body, hint))
    }

    /// Math until `close`, which is left, or in a cloze until its `::` or `}}`. `None` if it
    /// doesn't end.
    fn math_parts(&mut self, close: &str, in_cloze: bool) -> Option<Vec<MathPart>> {
        let mut parts = Vec::new();
        let mut tex = String::new();
        // Braces this cloze's TeX opened: its `}}` while one is open is TeX's
        let mut depth = 0usize;
        loop {
            if self.pos >= self.s.len() {
                return None;
            }
            if self.rest().starts_with(close)
                || in_cloze
                    && depth == 0
                    && (self.rest().starts_with("::") || self.rest().starts_with("}}"))
            {
                break;
            }
            if self.rest().starts_with('\\') && self.rest().len() > 1 {
                tex.push(self.advance_char());
                tex.push(self.advance_char());
                continue;
            }
            if self.rest().starts_with('{') && self.cloze_start().is_none() {
                depth += 1;
            } else if self.rest().starts_with('}') {
                depth = depth.saturating_sub(1);
            }
            if let Some((number, len)) = self.cloze_start() {
                let start = self.pos;
                self.pos += len;
                if let Some((Some(body), hint)) = self.cloze_rest(|p| p.math_parts(close, true)) {
                    if !tex.is_empty() {
                        parts.push(MathPart::Tex(std::mem::take(&mut tex)));
                    }
                    parts.push(MathPart::Cloze { number, body, hint });
                    continue;
                }
                self.pos = start;
                tex.push_str(&self.s[start..start + len]);
                self.pos += len;
                continue;
            }
            tex.push(self.advance_char());
        }
        if !tex.is_empty() {
            parts.push(MathPart::Tex(tex));
        }
        Some(parts)
    }
}

/// How often each cloze number appears
fn count_numbers(nodes: &[Node], counts: &mut Vec<(u32, usize)>) {
    fn add(counts: &mut Vec<(u32, usize)>, number: u32) {
        match counts.iter_mut().find(|(n, _)| *n == number) {
            Some((_, count)) => *count += 1,
            None => counts.push((number, 1)),
        }
    }
    fn math(parts: &[MathPart], counts: &mut Vec<(u32, usize)>) {
        for part in parts {
            if let MathPart::Cloze { number, body, .. } = part {
                add(counts, *number);
                math(body, counts);
            }
        }
    }
    for node in nodes {
        match node {
            Node::Cloze { number, body, .. } => {
                add(counts, *number);
                count_numbers(body, counts);
            }
            Node::Math { parts, .. } => math(parts, counts),
            Node::Text(_) | Node::Latex(_) => {}
        }
    }
}

struct Emitter<'a> {
    markup: &'a Markup,
    counts: Vec<(u32, usize)>,
    /// The numbers of the clozes written so far, each once, in the order they first appear
    seen: Vec<u32>,
    merged: Vec<u32>,
    out: String,
}

impl Emitter<'_> {
    /// The settings of the next cloze of `number`
    fn settings(&mut self, number: u32, hint: Option<&str>) -> String {
        let first = !self.seen.contains(&number);
        if first {
            self.seen.push(number);
        }
        let repeated = self
            .counts
            .iter()
            .any(|(n, count)| *n == number && *count > 1);
        let mut settings = Vec::new();
        if repeated {
            settings.push(format!("g:{number}"));
        }
        if first {
            settings.push(format!("o:{}", self.seen.len()));
        }
        if let Some(hint) = hint {
            let hint = Markup::strip(hint)
                .replace([']', ';', '\n', '\r'], " ")
                .trim()
                .to_string();
            if !hint.is_empty() {
                settings.push(format!("h:{hint}"));
            }
        }
        settings.join(";")
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Text(text) => self.out.push_str(&self.markup.expand(&escape_text(text))),
                Node::Latex(latex) => self.out.push_str(&tex(latex)),
                Node::Cloze { number, body, hint } => {
                    let settings = self.settings(*number, hint.as_deref());
                    let _ = write!(self.out, "{{{{[{settings}] ");
                    self.nodes(body);
                    self.out.push_str(" }}");
                }
                Node::Math { display, parts } => self.math(*display, parts),
            }
        }
    }

    fn math(&mut self, display: bool, parts: &[MathPart]) {
        let has_cloze = parts.iter().any(|p| matches!(p, MathPart::Cloze { .. }));
        if !has_cloze {
            let tex = parts_tex(parts);
            let tex = tex.trim();
            if !tex.is_empty() {
                let delimiter = if display { "$$" } else { "$" };
                let _ = write!(self.out, "{delimiter}{tex}{delimiter}");
            }
            return;
        }
        if pieces_balanced(parts) {
            self.split_math(display, parts);
            return;
        }
        // One cloze of the whole, with every answer shown
        let mut numbers = Vec::new();
        math_numbers(parts, &mut numbers);
        let first = numbers[0];
        for number in &numbers[1..] {
            if *number != first && !self.merged.contains(number) {
                self.merged.push(*number);
            }
        }
        let settings = self.settings(first, None);
        let prefix = if display { r"\displaystyle " } else { "" };
        let _ = write!(
            self.out,
            "{{{{[{settings}] ${prefix}{}$ }}}}",
            parts_tex(parts).trim()
        );
    }

    /// Math with clozes in it, as math between clozes of math
    fn split_math(&mut self, display: bool, parts: &[MathPart]) {
        let prefix = if display { r"\displaystyle " } else { "" };
        for part in parts {
            match part {
                MathPart::Tex(t) => {
                    let tex = tex(t);
                    let tex = tex.trim();
                    if !tex.is_empty() {
                        let _ = write!(self.out, "${prefix}{tex}$");
                    }
                }
                MathPart::Cloze { number, body, hint } => {
                    let settings = self.settings(*number, hint.as_deref());
                    let _ = write!(self.out, "{{{{[{settings}] ");
                    self.split_math(display, body);
                    self.out.push_str(" }}");
                }
            }
        }
    }
}

/// TeX as written in a note: without marks, and on one line, as a blank line would end the math
fn tex(t: &str) -> String {
    Markup::strip(t).replace(['\n', '\r'], " ")
}

/// The TeX of math, with its clozes' answers in place
fn parts_tex(parts: &[MathPart]) -> String {
    let mut out = String::new();
    for part in parts {
        match part {
            MathPart::Tex(t) => out.push_str(&tex(t)),
            MathPart::Cloze { body, .. } => out.push_str(&parts_tex(body)),
        }
    }
    out
}

fn math_numbers(parts: &[MathPart], numbers: &mut Vec<u32>) {
    for part in parts {
        if let MathPart::Cloze { number, body, .. } = part {
            numbers.push(*number);
            math_numbers(body, numbers);
        }
    }
}

/// Whether each piece of TeX between clozes closes the braces it opens
fn pieces_balanced(parts: &[MathPart]) -> bool {
    parts.iter().all(|part| match part {
        MathPart::Tex(tex) => {
            let mut depth = 0i32;
            let mut escaped = false;
            for c in tex.chars() {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth < 0 {
                            return false;
                        }
                    }
                    _ => {}
                }
            }
            depth == 0
                && !tex.trim_end().ends_with(['^', '_'])
                && !tex.trim_end().ends_with(r"\left")
        }
        MathPart::Cloze { body, .. } => pieces_balanced(body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Media named as the package has them, stored as `spares-media/<kind>/<name>`
    #[derive(Default)]
    struct Context {
        missing: Vec<&'static str>,
        warnings: Vec<String>,
    }

    impl FieldContext for Context {
        fn media(&mut self, kind: MediaKind, name: &str) -> Option<String> {
            if self.missing.contains(&name) {
                self.warn(format!("missing {name}"));
                return None;
            }
            Some(format!("spares-media/{}/{name}", kind.as_str()))
        }
        fn warn(&mut self, warning: String) {
            self.warnings.push(warning);
        }
    }

    fn convert(raw: &str, clozes: bool) -> Converted {
        field_to_markdown(raw, clozes, &mut Context::default())
    }

    fn text(raw: &str) -> String {
        convert(raw, false).text
    }

    fn clozes(raw: &str) -> (String, Vec<u32>) {
        let converted = convert(raw, true);
        (converted.text, converted.cloze_numbers)
    }

    #[test]
    fn text_is_escaped_so_it_shows_as_in_anki() {
        assert_eq!(text("Mitochondria"), "Mitochondria");
        assert_eq!(text("Prices: $5 and $10"), r"Prices: \$5 and \$10");
        assert_eq!(text("a *literal* star"), r"a \*literal\* star");
        assert_eq!(text("{{double braces}}"), r"\{{double braces\}}");
        // `&amp;lt;` is the text `&lt;`, which Markdown would show as `<`
        assert_eq!(text("&lt;tag&gt; &amp; &amp;lt;"), r"\<tag> & \&lt;");
        assert_eq!(text("&amp;copy; is an entity"), r"\&copy; is an entity");
        assert_eq!(text(r"C:\Users and `code`"), r"C:\\Users and \`code\`");
        assert_eq!(text("x^2 and H~2~O"), r"x\^2 and H\~2\~O");
        assert_eq!(
            text("snake_case but _emphasis_"),
            r"snake_case but \_emphasis\_"
        );
        assert_eq!(text("[1] and [a](b)"), r"\[1\] and \[a\](b)");
        assert_eq!(text("# not a heading"), r"\# not a heading");
        assert_eq!(text("- a dash<br>-1 degrees"), "\\- a dash\n\n-1 degrees");
        assert_eq!(
            text("a {{c1::cloze}} in a Basic note"),
            r"a \{{c1::cloze\}} in a Basic note"
        );
        // Its own marks can't be faked
        assert_eq!(text("\u{E000}0\u{E001}"), "0");
    }

    #[test]
    fn html_formatting_becomes_markdown() {
        assert_eq!(
            text("<b>bold</b>, <i>italic</i>, <strong> spaced </strong>, <b></b>end"),
            "**bold**, *italic*,  **spaced** , end"
        );
        assert_eq!(text("H<sub>2</sub>O and x<sup>2</sup>"), "H~2~O and x^2^");
        assert_eq!(text("<code>a*b</code>"), "`a*b`");
        assert_eq!(
            text(r#"see <a href="https://example.com/a b">the docs</a>"#),
            "see [the docs](<https://example.com/a b>)"
        );
        assert_eq!(text("<span style=\"color: red\">red</span>"), "red");
        assert_eq!(text("<b>a <b>nested</b> b</b>"), "**a nested b**");
        assert_eq!(text("<b>a <i>b</i></b>"), "**a *b***");
    }

    #[test]
    fn lines_and_lists() {
        assert_eq!(text("one<br>two<div>three</div>"), "one\n\ntwo\n\nthree");
        assert_eq!(
            text("Items: <ul><li>first</li><li>second</li></ul><div>after</div>"),
            "Items:\n\n- first\n- second\n\nafter"
        );
        assert_eq!(text("<ol><li>a</li><li>b</li></ol>"), "1. a\n1. b");
        assert_eq!(
            text("<ul><li>a<ul><li>b</li></ul></li></ul>"),
            "- a\n    - b"
        );
        assert_eq!(text("<br><br>  spaced  <br><br>"), "spaced");
        assert_eq!(text("a<hr>b"), "a\n\n---\n\nb");
    }

    #[test]
    fn media_become_links() {
        let mut context = Context {
            missing: vec!["gone.png", "gone.mp3"],
            ..Context::default()
        };
        let converted = field_to_markdown(
            r#"<img src="cell.png"> <img src='my diagram ü.png' alt=x> <img src="gone.png"> [sound:a &amp; b.mp3][sound:gone.mp3] <img src="https://example.com/x.png">"#,
            false,
            &mut context,
        );
        assert_eq!(
            converted.text,
            "![](spares-media/image/cell.png) ![](<spares-media/image/my diagram ü.png>) ![gone.png]() [a & b.mp3](<spares-media/audio/a & b.mp3>) ![](https://example.com/x.png)"
        );
        assert_eq!(context.warnings, ["missing gone.png", "missing gone.mp3"]);
    }

    #[test]
    fn math_becomes_dollars() {
        assert_eq!(
            text(r"\(x^2\) and \[\int_0^1 x\,dx\] and [$]a[/$] and [$$]b[/$$]"),
            r"$x^2$ and $$\int_0^1 x\,dx$$ and $a$ and $$b$$"
        );
        // Spaces inside, which `$` can't have
        assert_eq!(text(r"\( x \)"), "$x$");
        assert_eq!(
            text(r"[latex]\begin{tikzpicture}\end{tikzpicture}[/latex]"),
            r"\begin{tikzpicture}\end{tikzpicture}"
        );
        // Unclosed: text
        assert_eq!(text(r"\(x"), r"\\(x");
        // Math isn't escaped
        assert_eq!(text(r"\(a*b_{c}\)"), r"$a*b_{c}$");
    }

    #[test]
    fn clozes_become_spares_clozes() {
        assert_eq!(
            clozes("The capital of {{c1::France::country}} is {{c2::Paris}}"),
            (
                "The capital of {{[o:1;h:country] France }} is {{[o:2] Paris }}".to_string(),
                vec![1, 2]
            )
        );
        // A number written twice is one card; numbers needn't start at 1 or be consecutive
        assert_eq!(
            clozes("{{c3::a}} {{c1::b}} {{c3::c}}"),
            (
                "{{[g:3;o:1] a }} {{[o:2] b }} {{[g:3] c }}".to_string(),
                vec![3, 1]
            )
        );
        // The hint is after the first `::`, as Anki splits it
        assert_eq!(
            clozes("{{c1::std::vector}} {{c2::a::b::c}}"),
            (
                "{{[o:1;h:vector] std }} {{[o:2;h:b::c] a }}".to_string(),
                vec![1, 2]
            )
        );
        // Nested
        assert_eq!(
            clozes("{{c1::outer {{c2::inner}} text}}"),
            (
                "{{[o:1] outer {{[o:2] inner }} text }}".to_string(),
                vec![1, 2]
            )
        );
        // Escaped inside, formatted, and never closed
        assert_eq!(
            clozes("{{c1::<b>$5</b>}} {{c2::open"),
            (r"{{[o:1] **\$5** }} \{{c2::open".to_string(), vec![1])
        );
        // Not clozes: `c0`, no `::`
        assert_eq!(
            clozes("{{c0::a}} {{c1:b}}"),
            (r"\{{c0::a\}} \{{c1:b\}}".to_string(), vec![])
        );
        // A hint's characters that would end the settings
        assert_eq!(
            clozes("{{c1::a::x]; y}}"),
            ("{{[o:1;h:x   y] a }}".to_string(), vec![1])
        );
    }

    #[test]
    fn clozes_in_math_split_it() {
        // Whole math in a cloze
        assert_eq!(
            clozes(r"is {{c1::\(2x\)::power rule}}"),
            ("is {{[o:1;h:power rule] $2x$ }}".to_string(), vec![1])
        );
        // A cloze inside inline math
        assert_eq!(
            clozes(r"\(a^2 + {{c1::b^2}} = c^2\)"),
            ("$a^2 +${{[o:1] $b^2$ }}$= c^2$".to_string(), vec![1])
        );
        // Inside display math, with a `}}` of its own TeX
        assert_eq!(
            clozes(r"\[\int_0^1 x\,dx = {{c4::\frac{1}{2}}}\]"),
            (
                r"$\displaystyle \int_0^1 x\,dx =${{[o:1] $\displaystyle \frac{1}{2}$ }}"
                    .to_string(),
                vec![4]
            )
        );
        // A cloze inside a group: the pieces wouldn't be TeX, so the math is one cloze, of the
        // first number
        let converted = convert(r"\(\frac{ {{c1::a}} }{ {{c2::b}} }\)", true);
        assert_eq!(converted.text, r"{{[o:1] $\frac{ a }{ b }$ }}");
        assert_eq!(
            (converted.cloze_numbers, converted.merged),
            (vec![1], vec![2])
        );
        // A superscript's argument
        let converted = convert(r"\(x^{{c1::2}}\)", true);
        assert_eq!(converted.text, r"{{[o:1] $x^2$ }}");
    }

    #[test]
    fn speech_is_taken_out() {
        let converted = convert("[anki:tts lang=fr_FR]bonjour[/anki:tts]", false);
        assert_eq!(converted.text, "bonjour");
        assert_eq!(converted.tts.len(), 1);
    }
}
