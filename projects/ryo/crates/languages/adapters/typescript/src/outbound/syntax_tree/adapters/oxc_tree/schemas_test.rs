//! Unit tests for `oxc_tree::schemas` grammar projections and lexical classifiers.

use super::super::types::LexicalContext;
use super::{dialect_of, gap, lexical_kind, parse_options, source_type_of, token_kind};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use oxc_parser::Kind as Lexeme;
use oxc_span::Span;
use ryo_language::NameText;
use ryo_language::connection::errors::WalkError;

#[derive(Clone, Copy, Debug)]
enum Given {
    Dialect(&'static str),
    JsxDefault(Dialect),
    Lexeme(Lexeme),
    Contextual(LexicalContext, Lexeme),
    Gap(&'static str, u32, u32),
    NoParens,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Dialect(Dialect),
    JsxEnabled(bool),
    Kind(Kind),
    Gap(Span, Extra),
    PreserveParens(bool),
}

type Input = Given;
type Value = Seen;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("typescript_extension_resolves"),
        word: Word::Succeeds,
        input: || Given::Dialect("app.ts"),
        expect: Expect::Value(Seen::Dialect(Dialect::TypeScript)),
    },
    Case {
        name: CaseName("unknown_extension_is_refused"),
        word: Word::Refuses,
        input: || Given::Dialect("notes.txt"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("javascript_enables_jsx"),
        word: Word::Succeeds,
        input: || Given::JsxDefault(Dialect::JavaScript),
        expect: Expect::Value(Seen::JsxEnabled(true)),
    },
    Case {
        name: CaseName("parens_omitted_for_estree"),
        word: Word::Succeeds,
        input: || Given::NoParens,
        expect: Expect::Value(Seen::PreserveParens(false)),
    },
    Case {
        name: CaseName("boolean_lexeme_maps_to_boolean_token"),
        word: Word::Succeeds,
        input: || Given::Lexeme(Lexeme::True),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Boolean))),
    },
    Case {
        name: CaseName("jsx_name_refines_identifier_to_jsx_identifier"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::JsxName, Lexeme::Ident),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::JsxIdentifier))),
    },
    Case {
        name: CaseName("jsx_string_refines_string_to_jsx_text"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::JsxString, Lexeme::Str),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::JsxText))),
    },
    Case {
        name: CaseName("property_context_refines_keyword_to_identifier"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::Identifier, Lexeme::Default),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Identifier))),
    },
    Case {
        name: CaseName("whitespace_gap_splits_before_text"),
        word: Word::Succeeds,
        input: || Given::Gap("  \tabc", 0, 6),
        expect: Expect::Value(Seen::Gap(Span::new(0, 3), Extra::Whitespace)),
    },
    Case {
        name: CaseName("non_whitespace_gap_maps_to_error_extra"),
        word: Word::Succeeds,
        input: || Given::Gap("  \tabc", 3, 6),
        expect: Expect::Value(Seen::Gap(Span::new(3, 6), Extra::Error)),
    },
];

fn subject(input: Given) -> Result<Seen, WalkError> {
    match input {
        Given::Dialect(path) => dialect_of(NameText::from(path)).map(Seen::Dialect),
        Given::JsxDefault(dialect) => {
            source_type_of(dialect).map(|st| Seen::JsxEnabled(st.is_jsx()))
        }
        Given::Lexeme(lexeme) => token_kind(lexeme)
            .map(Seen::Kind)
            .map_err(|_unknown| WalkError::Library),
        Given::Contextual(context, lexeme) => token_kind(lexeme)
            .map(|base| Seen::Kind(lexical_kind(context, base)))
            .map_err(|_unknown| WalkError::Library),
        Given::Gap(text, start, end) => {
            let (span, extra) = gap(text, Span::new(start, end));
            Ok(Seen::Gap(span, extra))
        }
        Given::NoParens => Ok(Seen::PreserveParens(parse_options().preserve_parens)),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
