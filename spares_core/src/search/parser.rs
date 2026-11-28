use std::borrow::Cow;

use chrono::DateTime;
use chrono::NaiveDate;
use chrono::NaiveDateTime;
use chrono::Utc;
use miette::Error;
use miette::LabeledSpan;
use miette::WrapErr;
use miette::miette;

use crate::search::Atom;
use crate::search::Op;
use crate::search::RelativeDate;
use crate::search::Span;
use crate::search::Token;
use crate::search::TokenKind;
use crate::search::TokenTree;
use crate::search::label_error;
use crate::search::lexer::Lexer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParsedDate {
    /// A date without a time, like `2026-10-17`, which stands for that whole local day.
    Date(NaiveDate),
    /// An exact UTC instant, like `2026-10-17T14:30:00Z`.
    DateTime(DateTime<Utc>),
    /// A time without a zone, like `2026-10-17T14:30`, in local time.
    LocalDateTime(NaiveDateTime),
}

pub(crate) fn parse_date(date_str: &str) -> Result<ParsedDate, Error> {
    // A day (YYYY-MM-DD), in local time
    if let Ok(naive_date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
        return Ok(ParsedDate::Date(naive_date));
    }

    // Try parsing as DateTime<Utc> (YYYY-MM-DDTHH:MM:SSZ)
    if let Ok(datetime) = DateTime::parse_from_rfc3339(date_str) {
        return Ok(ParsedDate::DateTime(datetime.with_timezone(&Utc)));
    }

    // A time without a zone (YYYY-MM-DDTHH:MM or YYYY-MM-DDTHH:MM:SS), in local time
    for format in ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(datetime) = NaiveDateTime::parse_from_str(date_str, format) {
            return Ok(ParsedDate::LocalDateTime(datetime));
        }
    }

    Err(miette!(
        help = "Write a day like `2026-10-17`, or a time like `2026-10-17T14:30` (local) or `2026-10-17T14:30:00Z` (UTC)",
        "Invalid date `{date_str}`",
    ))
}

/// An error in `query`, with `label` marking `span`.
fn error_at(query: &str, span: std::ops::Range<usize>, label: &str, message: &str) -> Error {
    miette! {
        labels = vec![LabeledSpan::at(span, label.to_string())],
        "{message}",
    }
    .with_source_code(query.to_string())
}

pub(crate) struct Parser<'de> {
    whole: &'de str,
    lexer: Lexer<'de>,
}

impl<'de> Parser<'de> {
    pub(crate) fn new(input: &'de str) -> Self {
        Self {
            whole: input,
            lexer: Lexer::new(input),
        }
    }

    pub(crate) fn parse_expression(mut self) -> Result<TokenTree<'de>, Error> {
        let tree = self.parse_expression_within(0)?;
        // Parsing stops at a `)`, which is unmatched at the top level.
        match self.lexer.next() {
            None => Ok(hoist_modifiers(tree)),
            Some(Err(e)) => Err(e),
            Some(Ok(token)) => Err(error_at(
                self.whole,
                token.span,
                &format!("unexpected {}", token.kind.describe()),
                "This `)` has no matching `(`",
            )),
        }
    }

    #[allow(clippy::too_many_lines, reason = "main parser method")]
    pub(crate) fn parse_expression_within(&mut self, min_bp: u8) -> Result<TokenTree<'de>, Error> {
        let lhs = match self.lexer.next() {
            Some(Ok(token)) => token,
            // Something is missing after an operator, like the value in `tag=`.
            None if min_bp > 0 => {
                let end = self.whole.len();
                return Err(error_at(
                    self.whole,
                    end..end,
                    "expected a search term here",
                    "The query ends too early",
                ));
            }
            None => return Ok(TokenTree::Atom(Atom::Nil, Span::default())),
            Some(Err(e)) => {
                return Err(e).wrap_err("on left-hand side");
            }
        };
        let span = Span::from(lhs.span.clone());
        let mut lhs = match lhs {
            // atoms
            Token {
                kind: TokenKind::QuotedString,
                span: range,
            } => TokenTree::Atom(Atom::String(Token::unescape(&self.whole[range])), span),
            Token {
                kind: TokenKind::RawString,
                span: range,
            } => TokenTree::Atom(Atom::String(Cow::Borrowed(&self.whole[range])), span),
            Token {
                kind: TokenKind::String,
                span: range,
            } => TokenTree::Atom(Atom::Word(Cow::Borrowed(&self.whole[range])), span),
            Token {
                kind: TokenKind::Integer(n),
                ..
            } => TokenTree::Atom(Atom::Integer(n), span),
            Token {
                kind: TokenKind::Float(n),
                ..
            } => TokenTree::Atom(Atom::Float(n), span),
            Token {
                kind: TokenKind::True,
                ..
            } => TokenTree::Atom(Atom::Boolean(true), span),
            Token {
                kind: TokenKind::False,
                ..
            } => TokenTree::Atom(Atom::Boolean(false), span),
            Token {
                kind: TokenKind::Field,
                span: range,
            } => TokenTree::Atom(Atom::Field(Cow::Borrowed(&self.whole[range])), span),
            Token {
                kind: TokenKind::Date,
                span: range,
            } => TokenTree::Atom(Atom::DateLiteral(Cow::Borrowed(&self.whole[range])), span),
            Token {
                kind: TokenKind::RelativeDate,
                span: range,
            } => TokenTree::Atom(
                Atom::RelativeDate(RelativeDate::parse(&self.whole[range]).map_err(|e| {
                    label_error(miette!("{e}"), span, "this date")
                        .with_source_code(self.whole.to_string())
                })?),
                span,
            ),
            Token {
                kind: TokenKind::Regex,
                span: range,
            } => TokenTree::Atom(Atom::Regex(Token::unescape_regex(&self.whole[range])), span),

            // groups
            Token {
                kind: TokenKind::LeftParen,
                span: open,
            } => {
                if let Some(Ok(Token {
                    kind: TokenKind::RightParen,
                    span: close,
                })) = self.lexer.peek()
                {
                    let close_end = close.end;
                    self.lexer.next();
                    return Err(error_at(
                        self.whole,
                        open.start..close_end,
                        "nothing inside these parentheses",
                        "Empty parentheses",
                    ));
                }
                let lhs = self
                    .parse_expression_within(0)
                    .wrap_err("in bracketed expression")?;
                // The inner expression stops at a `)` or the end of the query.
                match self.lexer.next() {
                    Some(Ok(close)) if close.kind == TokenKind::RightParen => {}
                    Some(Err(e)) => return Err(e),
                    _ => {
                        return Err(error_at(
                            self.whole,
                            open,
                            "this `(` is never closed",
                            "Missing `)`",
                        ));
                    }
                }
                TokenTree::Cons(Op::Group, vec![lhs])
            }

            // unary prefix expressions
            Token {
                kind: TokenKind::Minus,
                // | TokenKind::GreaterThan
                // | TokenKind::GreaterThanEqual
                // | TokenKind::LessThan
                // | TokenKind::LessThanEqual,
                ..
            } => {
                let op = match lhs.kind {
                    TokenKind::Minus => Op::Minus,
                    // TokenKind::GreaterThan => Op::GreaterThan,
                    // TokenKind::GreaterThanEqual => Op::GreaterThanEqual,
                    // TokenKind::LessThan => Op::LessThan,
                    // TokenKind::LessThanEqual => Op::LessThanEqual,
                    _ => unreachable!("by the outer match arm pattern"),
                };
                let ((), r_bp) = prefix_binding_power(op);
                let rhs = self
                    .parse_expression_within(r_bp)
                    .wrap_err("in right-hand side")?;
                TokenTree::Cons(op, vec![rhs])
            }

            token => {
                return Err(error_at(
                    self.whole,
                    token.span,
                    &format!("found {}", token.kind.describe()),
                    "Expected a search term",
                ));
            }
        };

        loop {
            let op = self.lexer.peek();
            if op.is_some_and(|op| op.is_err()) {
                return Err(self
                    .lexer
                    .next()
                    .expect("checked Some above")
                    .expect_err("checked Err above"))
                .wrap_err("in place of expected operator");
            }
            let op = op.map(|res| res.as_ref().expect("handled Err above"));
            // `field!=value` is `-(field=value)`.
            let negate = op.is_some_and(|token| token.kind == TokenKind::NotEqual);
            let op = match op {
                Some(Token {
                    kind: TokenKind::RightParen,
                    ..
                })
                | None => break,
                Some(Token {
                    kind: TokenKind::Minus,
                    ..
                }) => Op::Minus,
                Some(Token {
                    kind: TokenKind::LessThanEqual,
                    ..
                }) => Op::LessThanEqual,
                Some(Token {
                    kind: TokenKind::GreaterThanEqual,
                    ..
                }) => Op::GreaterThanEqual,
                Some(Token {
                    kind: TokenKind::LessThan,
                    ..
                }) => Op::LessThan,
                Some(Token {
                    kind: TokenKind::GreaterThan,
                    ..
                }) => Op::GreaterThan,
                Some(Token {
                    kind: TokenKind::And,
                    ..
                }) => Op::And,
                Some(Token {
                    kind: TokenKind::Or,
                    ..
                }) => Op::Or,
                Some(Token {
                    kind: TokenKind::Equal | TokenKind::NotEqual,
                    ..
                }) => Op::Equal,
                Some(Token {
                    kind: TokenKind::Tilde,
                    ..
                }) => Op::Tilde,
                Some(token) => {
                    return Err(error_at(
                        self.whole,
                        token.span.clone(),
                        &format!("found {}", token.kind.describe()),
                        "Expected an operator like `and`, `or` or `=`",
                    ));
                }
            };

            if let Some((l_bp, ())) = postfix_binding_power(op) {
                if l_bp < min_bp {
                    break;
                }
                self.lexer.next();

                // lhs = match op {
                //     // Op::Call => TokenTree::Call {
                //     //     callee: Box::new(lhs),
                //     //     arguments: self
                //     //         .parse_fun_call_arguments()
                //     //         .wrap_err("in function call arguments")?,
                //     // },
                //     _ => TokenTree::Cons(op, vec![lhs]),
                // };
                lhs = TokenTree::Cons(op, vec![lhs]);
                continue;
            }

            if let Some((l_bp, r_bp)) = infix_binding_power(op) {
                if l_bp < min_bp {
                    break;
                }
                self.lexer.next();

                lhs = {
                    let rhs = self
                        .parse_expression_within(r_bp)
                        .wrap_err_with(|| format!("on the right-hand side of {lhs} {op}"))?;
                    let tree = TokenTree::Cons(op, vec![lhs, rhs]);
                    if negate {
                        TokenTree::Cons(Op::Minus, vec![tree])
                    } else {
                        tree
                    }
                };
                continue;
            }

            break;
        }

        Ok(lhs)
    }
}

/// Whether `tree` is a `sort_by_asc`, `sort_by_desc` or `limit` term, which changes how results
/// are returned rather than which items match.
fn is_modifier(tree: &TokenTree) -> bool {
    matches!(
        tree,
        TokenTree::Cons(Op::Equal, children)
            if matches!(
                children.first(),
                Some(TokenTree::Atom(Atom::Field(field), _))
                    if matches!(field.as_ref(), "sort_by_asc" | "sort_by_desc" | "limit")
            )
    )
}

/// Moves each sort and limit to the end of the parentheses it is written in, or of the whole
/// query, so that it applies to all of them however `and` and `or` group the rest. For example,
/// `(a limit=2) or (b limit=1) limit=10` limits the whole `or` to 10, and
/// `tag=a or tag=b sort_by_asc=c.due` sorts both tags.
fn hoist_modifiers(tree: TokenTree<'_>) -> TokenTree<'_> {
    fn strip<'de>(
        tree: TokenTree<'de>,
        modifiers: &mut Vec<TokenTree<'de>>,
    ) -> Option<TokenTree<'de>> {
        match tree {
            TokenTree::Cons(op @ (Op::And | Op::Or), children) => {
                let mut kept = children
                    .into_iter()
                    .filter_map(|child| strip(child, modifiers))
                    .collect::<Vec<_>>();
                match kept.len() {
                    0 => None,
                    1 => kept.pop(),
                    _ => Some(TokenTree::Cons(op, kept)),
                }
            }
            tree if is_modifier(&tree) => {
                modifiers.push(tree);
                None
            }
            tree => Some(hoist_within(tree)),
        }
    }
    // Groups start a new scope. A modifier directly under `-` is left for the evaluator to reject.
    fn hoist_within(tree: TokenTree<'_>) -> TokenTree<'_> {
        match tree {
            TokenTree::Cons(Op::Group, children) => TokenTree::Cons(
                Op::Group,
                children.into_iter().map(hoist_modifiers).collect(),
            ),
            TokenTree::Cons(Op::Minus, children) => {
                TokenTree::Cons(Op::Minus, children.into_iter().map(hoist_within).collect())
            }
            tree => tree,
        }
    }
    let mut modifiers = Vec::new();
    let rest = strip(tree, &mut modifiers);
    let mut terms = rest.into_iter().chain(modifiers).collect::<Vec<_>>();
    match terms.len() {
        0 => TokenTree::Atom(Atom::Nil, Span::default()),
        1 => terms.pop().expect("one term"),
        _ => TokenTree::Cons(Op::And, terms),
    }
}

fn prefix_binding_power(op: Op) -> ((), u8) {
    match op {
        Op::Minus => ((), 4),
        // Op::LessThan | Op::LessThanEqual | Op::GreaterThan | Op::GreaterThanEqual => ((), 11),
        _ => panic!("bad op: {:?}", op),
    }
}

fn postfix_binding_power(_op: Op) -> Option<(u8, ())> {
    None
}

fn infix_binding_power(op: Op) -> Option<(u8, u8)> {
    let res = match op {
        // `and`, written or implied by a space, binds tighter than `or`, so `a or b c` is
        // `a or (b and c)`.
        Op::Or => (1, 2),
        Op::And => (3, 4),
        Op::LessThan | Op::LessThanEqual | Op::GreaterThan | Op::GreaterThanEqual => (6, 5),
        Op::Equal | Op::Tilde => (11, 10),
        // Op::Field => (16, 15),
        _ => return None,
    };
    Some(res)
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;

    #[test]
    fn test_parser_basic() {
        let inputs = [
            "dog and tag or tag~math or -card.special_state=scheduler_buried a b",
            r##"tag~"math \"test" and tag~#"math "test"# and (c.stability>=2 or -c.special_state=suspended)"##,
            r#"a="b"=c"#,
            r"-(tag=how-a-car-works parser_name=markdown)",
            "",
        ];
        for input in inputs {
            let parser = Parser::new(input);
            let token_tree = parser.parse_expression();
            assert!(token_tree.is_ok());
        }
    }

    #[test]
    fn test_parser_advanced_1() {
        let input = r#"dog and tag~"math\" test" or -c.special_state=scheduler_buried"#;
        let parser = Parser::new(input);
        let token_tree_res = parser.parse_expression();
        assert!(token_tree_res.is_ok());
        let token_tree = token_tree_res.unwrap();
        assert_eq!(
            token_tree,
            TokenTree::Cons(
                Op::Or,
                vec![
                    TokenTree::Cons(
                        Op::And,
                        vec![
                            TokenTree::Cons(
                                Op::Tilde,
                                vec![
                                    TokenTree::Atom(
                                        Atom::Field(Cow::Borrowed("")),
                                        Span::default()
                                    ),
                                    TokenTree::Atom(
                                        Atom::Word(Cow::Borrowed("dog")),
                                        Span::default()
                                    ),
                                ]
                            ),
                            TokenTree::Cons(
                                Op::Tilde,
                                vec![
                                    TokenTree::Atom(
                                        Atom::Field(Cow::Borrowed("tag")),
                                        Span::default()
                                    ),
                                    TokenTree::Atom(
                                        Atom::String(Cow::Borrowed("math\" test")),
                                        Span::default()
                                    )
                                ]
                            )
                        ]
                    ),
                    TokenTree::Cons(
                        Op::Minus,
                        vec![TokenTree::Cons(
                            Op::Equal,
                            vec![
                                TokenTree::Atom(
                                    Atom::Field(Cow::Borrowed("c.special_state")),
                                    Span::default()
                                ),
                                TokenTree::Atom(
                                    Atom::Word(Cow::Borrowed("scheduler_buried")),
                                    Span::default()
                                ),
                            ]
                        )]
                    )
                ]
            )
        );
    }

    #[test]
    fn test_parser_minus_precedence() {
        let input = r"-tag=how-a-car-works parser_name=markdown";
        let parser = Parser::new(input);
        let token_tree_res = parser.parse_expression();
        assert!(token_tree_res.is_ok());
        let token_tree = token_tree_res.unwrap();
        assert_eq!(
            token_tree,
            TokenTree::Cons(
                Op::And,
                vec![
                    TokenTree::Cons(
                        Op::Minus,
                        vec![TokenTree::Cons(
                            Op::Equal,
                            vec![
                                TokenTree::Atom(Atom::Field(Cow::Borrowed("tag")), Span::default()),
                                TokenTree::Atom(
                                    Atom::Word(Cow::Borrowed("how-a-car-works")),
                                    Span::default()
                                ),
                            ]
                        ),]
                    ),
                    TokenTree::Cons(
                        Op::Equal,
                        vec![
                            TokenTree::Atom(
                                Atom::Field(Cow::Borrowed("parser_name")),
                                Span::default()
                            ),
                            TokenTree::Atom(Atom::Word(Cow::Borrowed("markdown")), Span::default()),
                        ]
                    ),
                ]
            )
        );
    }

    #[test]
    fn and_binds_tighter_than_or() {
        let parse = |input| Parser::new(input).parse_expression().unwrap().to_string();
        assert_eq!(parse("a or b c"), "(or (~  a) (and (~  b) (~  c)))");
        assert_eq!(parse("a b or c"), "(or (and (~  a) (~  b)) (~  c))");
        assert_eq!(
            parse("-a or b and c"),
            "(or (not (~  a)) (and (~  b) (~  c)))"
        );
    }

    #[test]
    fn not_equal_and_not_negate() {
        let parse = |input| Parser::new(input).parse_expression().unwrap().to_string();
        assert_eq!(parse("c.state!=0"), "(not (= c.state 0))");
        assert_eq!(parse("not tag=math"), parse("-tag=math"));
        assert_eq!(parse("dog NOT (a or b)"), parse("dog -(a or b)"));
        assert_eq!(parse("\"not\""), r#"(~  "not")"#);
    }

    #[test]
    fn a_query_in_parentheses_is_a_value() {
        let parse = |input| Parser::new(input).parse_expression().unwrap().to_string();
        assert_eq!(
            parse("linked_to_note=(tag=math) dog"),
            "(and (= linked_to_note (group (= tag math))) (~  dog))"
        );
        assert_eq!(
            parse("-linked_from_note=(linked_to_note=(a or b))"),
            "(not (= linked_from_note (group (= linked_to_note (group (or (~  a) (~  b)))))))"
        );
    }

    #[test]
    fn sorts_and_limits_apply_to_their_parentheses() {
        let parse = |input| Parser::new(input).parse_expression().unwrap().to_string();
        assert_eq!(
            parse("(a limit=2) or (b limit=1) limit=10"),
            "(and (or (group (and (~  a) (= limit 2))) (group (and (~  b) (= limit 1)))) (= limit 10))"
        );
        assert_eq!(
            parse("a or b sort_by_asc=c.due"),
            "(and (or (~  a) (~  b)) (= sort_by_asc c.due))"
        );
        assert_eq!(parse("limit=5"), "(= limit 5)");
        assert_eq!(parse("-limit=5"), "(not (= limit 5))");
    }

    #[test]
    fn test_parser_equals_associativity() {
        let input = r"custom_data.array[0].key>=1";
        let token_tree = Parser::new(input).parse_expression().unwrap();
        assert_eq!(
            token_tree,
            TokenTree::Cons(
                Op::GreaterThanEqual,
                vec![
                    TokenTree::Atom(
                        Atom::Field(Cow::Borrowed("custom_data.array[0].key")),
                        Span::default()
                    ),
                    TokenTree::Atom(Atom::Integer(1), Span::default()),
                ]
            )
        );
    }
}
