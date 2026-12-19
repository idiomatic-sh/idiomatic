//! The native tokenizer census is either mapped or explicitly absent at EOF.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use swc_common::BytePos;
use swc_common::input::StringInput;
use swc_html_ast::Token;
use swc_html_parser::lexer::Lexer;

/// Scenarios exercising the tokenizer schema mapping.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Verifies each native token maps to its expected vocabulary name.
    Vocabulary,
    /// Verifies every native token category is either mapped or explicitly dropped.
    Every,
    /// Verifies EOF is explicitly dropped with a documented reason.
    End,
}

/// Answer produced by one tokenizer schema scenario.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// Space-separated vocabulary names.
    Names(String),
    /// Whether every native token category is accounted for.
    Accounted(bool),
    /// Reason a token category is dropped, if any.
    Dropped(Option<&'static str>),
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = Seen;
/// Unused failure type for infallible cases.
type Failure = ();

/// Case table for tokenizer schema coverage.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_native_token_category_has_its_own_kind"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value(Seen::Names(String::new())),
    },
    Case {
        name: CaseName("the_complete_native_token_census_is_accounted_for"),
        word: Word::Succeeds,
        input: || Given::Every,
        expect: Expect::Value(Seen::Accounted(true)),
    },
    Case {
        name: CaseName("end_of_input_has_no_source_token"),
        word: Word::Succeeds,
        input: || Given::End,
        expect: Expect::Value(Seen::Dropped(Some("EOF has no source bytes"))),
    },
];

/// Lexes a minimal document containing every native HTML token kind plus EOF.
fn library_kinds() -> Vec<Token> {
    let source = "<!doctype html><p>x</p><!--c-->";
    Lexer::new(StringInput::new(
        source,
        BytePos(1),
        BytePos(u32::try_from(source.len()).unwrap_or(u32::MAX) + 1),
    ))
    .map(|token| token.token)
    .chain(std::iter::once(Token::Eof))
    .collect()
}

/// Returns the explicit drop reason for native token variants without source bytes.
const fn dropped(kind: &Token) -> Option<&'static str> {
    match kind {
        Token::Eof => Some("EOF has no source bytes"),
        Token::Doctype { .. }
        | Token::StartTag { .. }
        | Token::EndTag { .. }
        | Token::Comment { .. }
        | Token::Character { .. } => None,
    }
}

/// Returns whether a native token is either mapped to a `Token` kind or explicitly dropped.
const fn accounted(kind: &Token) -> bool {
    super::token_kind(kind).is_some() || dropped(kind).is_some()
}

/// Evaluates one tokenizer schema scenario.
fn subject(input: Input) -> Value {
    match input {
        Given::Vocabulary => {
            let names = library_kinds()
                .iter()
                .filter_map(super::token_kind)
                .map(|kind| <&str>::from(syntax_types::kind_name(Kind::Token(kind))))
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(
                names, "doctype-token start-tag characters end-tag comment-token",
                "tokenizer vocabulary names mismatch"
            );
            Seen::Names(String::new())
        }
        Given::Every => Seen::Accounted(library_kinds().iter().all(accounted)),
        Given::End => Seen::Dropped(dropped(&Token::Eof)),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
