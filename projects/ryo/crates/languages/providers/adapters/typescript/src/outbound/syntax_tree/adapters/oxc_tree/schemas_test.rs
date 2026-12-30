//! Unit tests for `oxc_tree::schemas` grammar projections and lexical classifiers.

use super::super::schemas;
use super::super::types::LexicalContext;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use ryo_language::connection::errors::WalkError;

#[derive(Clone, Copy, Debug)]
enum Given {
    Dialect(&'static str),
    JsxDefault(Dialect),
    Contextual(LexicalContext, Kind),
    NoParens,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Dialect(Dialect),
    JsxEnabled(bool),
    Kind(Kind),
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
        name: CaseName("jsx_name_refines_identifier_to_jsx_identifier"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::JsxName, Kind::Token(Token::Identifier)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::JsxIdentifier))),
    },
    Case {
        name: CaseName("jsx_string_refines_string_to_jsx_text"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::JsxString, Kind::Token(Token::String)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::JsxText))),
    },
    Case {
        name: CaseName("property_context_refines_keyword_to_identifier"),
        word: Word::Succeeds,
        input: || Given::Contextual(LexicalContext::Identifier, Kind::Token(Token::Keyword)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Identifier))),
    },
];

fn subject(input: Given) -> Result<Seen, WalkError> {
    match input {
        Given::Dialect(path) => schemas::dialect_of(NameText::from(path)).map(Seen::Dialect),
        Given::JsxDefault(dialect) => {
            schemas::source_type_of(dialect).map(|st| Seen::JsxEnabled(st.is_jsx()))
        }
        Given::Contextual(context, base) => Ok(Seen::Kind(schemas::lexical_kind(context, base))),
        Given::NoParens => Ok(Seen::PreserveParens(
            schemas::parse_options().preserve_parens,
        )),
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
