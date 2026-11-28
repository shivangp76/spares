use unscanny::Scanner;

use crate::DelimiterErrorKind;
use crate::LibraryError;
use crate::parsers::ClozeMatch;

pub struct ClozeParser<'de> {
    s: Scanner<'de>,
    math_mode: bool,
    input: &'de str,
}

impl<'a> ClozeParser<'a> {
    pub fn new(input: &'a str) -> Self {
        Self {
            s: Scanner::new(input),
            math_mode: false,
            input,
        }
    }

    /// Returns clozes, ordered by their starting delim position. This means for nested clozes, the outer cloze will be returned first, then the inner cloze.
    pub fn next_cloze(&mut self) -> Result<Option<Vec<ClozeMatch>>, LibraryError> {
        let mut all_clozes = Vec::new();
        let mut current_clozes = Vec::new();

        loop {
            let cursor_start = self.s.cursor();
            match self.s.eat() {
                // HTML comment (`<!-- ... -->`, including `<!--- ... --->`)
                Some('<') if self.s.eat_if("!--") => {
                    self.s.eat_until("-->");
                    self.s.eat_if("-->");
                }
                // Escaped character
                Some('\\') => {
                    self.s.eat(); // Consume escaped character
                }
                // Handle math mode transitions
                Some('$') if !self.math_mode => {
                    self.s.eat_if('$');
                    self.math_mode = true;
                }
                Some('$') if self.math_mode => {
                    self.s.eat_if('$');
                    self.math_mode = false;
                }
                // Handle math blocks
                Some('`') if !self.math_mode && self.s.eat_if("``math") => {
                    self.math_mode = true;
                }
                Some('`') if self.math_mode && self.s.eat_if("``") => {
                    self.math_mode = false;
                }
                // Skip non-math fenced code blocks
                Some('`') if !self.math_mode && self.s.eat_if("``") => {
                    self.s.eat_until("```");
                    self.s.eat_if("```");
                }
                // Skip inline code spans (only outside math mode)
                Some('`') if !self.math_mode => {
                    self.s.eat_until(|c| c == '`' || c == '\n');
                    self.s.eat_if('`');
                }
                // Handle cloze opening
                Some('{') if self.s.eat_if('{') && !self.math_mode => {
                    let mut settings = None;
                    if self.s.eat_if('[') {
                        let settings_start_idx = self.s.cursor();
                        // A `\]` does not end the settings (see `SettingsSyntax::Cloze`)
                        while let Some(c) = self.s.peek()
                            && c != ']'
                        {
                            self.s.eat();
                            if c == '\\' {
                                self.s.eat();
                            }
                        }
                        let settings_end_idx = self.s.cursor();
                        self.s.eat_if(']');
                        settings = Some(settings_start_idx..settings_end_idx);
                    }
                    let cursor_end = self.s.cursor();
                    current_clozes.push((
                        cursor_start..cursor_end,
                        settings.filter(|x| !x.is_empty()).unwrap_or_default(),
                    ));
                }
                // Handle cloze closing
                Some('}') if self.s.eat_if('}') && !self.math_mode => {
                    if let Some((opener_range, settings)) = current_clozes.pop() {
                        all_clozes.push(ClozeMatch {
                            start_match: opener_range,
                            end_match: cursor_start..self.s.cursor(),
                            settings_match: settings,
                        });
                        if current_clozes.is_empty() {
                            break;
                        }
                    }
                }
                Some(_) => {}
                None => {
                    break;
                }
            }
        }

        if !current_clozes.is_empty() {
            return Err(LibraryError::Delimiter(
                DelimiterErrorKind::EndMatchNotFound {
                    src: self.input.to_string(),
                },
            ));
        }
        if all_clozes.is_empty() {
            Ok(None)
        } else {
            all_clozes.sort_by_key(|x| x.start_match.start);
            Ok(Some(all_clozes))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    #[test]
    fn test_basic_cloze() {
        let input = "Test {{basic}} cloze";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 5..7,
                end_match: 12..14,
                settings_match: Range::default(),
            }]]
        );
    }

    #[test]
    fn test_empty_settings() {
        let input = "Test {{[] basic}} cloze";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 5..9,
                end_match: 15..17,
                settings_match: Range::default(),
            }]]
        );
    }

    #[test]
    fn test_comment() {
        let input = "Test <!--- {{[] basic}} cloze ---> word";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        let expected: Vec<Vec<ClozeMatch>> = vec![];
        assert_eq!(all_clozes, expected);
    }

    #[test]
    fn test_escaped_character() {
        let input = "Test \\{{[] basic}} cloze";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        let expected: Vec<Vec<ClozeMatch>> = vec![];
        assert_eq!(all_clozes, expected);
    }

    #[test]
    fn test_unmatched_open() {
        let input = "Test \\{{ test";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        let expected: Vec<Vec<ClozeMatch>> = vec![];
        assert_eq!(all_clozes, expected);
    }

    #[test]
    fn test_math_mode() {
        let input = "Test {{[o:1] $ \\$ 3^{2^{2}}$}} complex";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 5..12,
                end_match: 28..30,
                settings_match: 8..11,
            }]]
        );
    }

    #[test]
    fn test_nested_cloze_1() {
        let input = "Test {{[o:1] outer {{inner}}}} complex";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![
                ClozeMatch {
                    start_match: 5..12,
                    end_match: 28..30,
                    settings_match: 8..11,
                },
                ClozeMatch {
                    start_match: 19..21,
                    end_match: 26..28,
                    settings_match: Range::default(),
                }
            ]]
        );
    }

    #[test]
    fn test_nested_cloze_2() {
        let input = "Test {{[o:1] outer {{inner}} {{sibling}}}} complex";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![
                ClozeMatch {
                    start_match: 5..12,
                    end_match: 40..42,
                    settings_match: 8..11,
                },
                ClozeMatch {
                    start_match: 19..21,
                    end_match: 26..28,
                    settings_match: Range::default(),
                },
                ClozeMatch {
                    start_match: 29..31,
                    end_match: 38..40,
                    settings_match: Range::default(),
                }
            ]]
        );
    }

    #[test]
    fn test_display_math() {
        let input = "Test $$\n  x = {{2}}\n$$ {{content}} end";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 23..25,
                end_match: 32..34,
                settings_match: Range::default(),
            },]]
        );
    }

    #[test]
    fn test_math_block() {
        let input = "Test ```math\nx = {{2}}\n``` {{content}} end";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 27..29,
                end_match: 36..38,
                settings_match: Range::default(),
            },]]
        );
    }

    #[test]
    fn test_empty_cloze() {
        let input = "Test {{}} end";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(
            all_clozes,
            vec![vec![ClozeMatch {
                start_match: 5..7,
                end_match: 7..9,
                settings_match: Range::default(),
            },]]
        );
    }

    #[test]
    fn test_unclosed_cloze_returns_err_instead_of_panicking() {
        let mut parser = ClozeParser::new("{{valid}} {{unclosed");
        assert!(parser.next_cloze().unwrap().is_some());
        assert!(parser.next_cloze().is_err());

        let mut parser = ClozeParser::new("{{[unclosed_settings");
        assert!(parser.next_cloze().is_err());
    }

    #[test]
    fn test_html_comment_and_code_skipped() {
        let input = "<!-- {{a}} --> `{{b}}` ```rust\n{{c}}\n``` {{d}}";
        let mut parser = ClozeParser::new(input);
        let mut all_clozes = Vec::new();
        while let Some(cloze) = parser.next_cloze().unwrap() {
            all_clozes.push(cloze);
        }
        assert_eq!(all_clozes.len(), 1);
        let m = &all_clozes[0][0];
        assert_eq!(&input[m.start_match.end..m.end_match.start], "d");
    }
}
