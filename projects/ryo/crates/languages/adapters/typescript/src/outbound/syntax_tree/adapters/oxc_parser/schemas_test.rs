//! Operator effects and lexical categories.
use super::ScriptEffect;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_parser::{Kind, Parser};
use oxc_span::SourceType;

#[derive(Clone, Copy, Debug)]
enum Example {
    Operator(&'static str),
    Lexeme(Kind),
}
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Effect(ScriptEffect),
    Token(Token),
}
type Input = Example;
type Value = Answer;
type Failure = Kind;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("dynamic_import_is_observable"),
        word: Word::Succeeds,
        input: || Input::Operator(r#"import("./side-effect.js")"#),
        expect: Expect::Value(Value::Effect(ScriptEffect::Observable)),
    },
    Case {
        name: CaseName("deleting_a_property_is_observable"),
        word: Word::Succeeds,
        input: || Input::Operator("delete obj.x"),
        expect: Expect::Value(Value::Effect(ScriptEffect::Observable)),
    },
    Case {
        name: CaseName("typeof_has_no_intrinsic_effect"),
        word: Word::Succeeds,
        input: || Input::Operator("typeof obj.x"),
        expect: Expect::Value(Value::Effect(ScriptEffect::Pure)),
    },
    Case {
        name: CaseName("plus_punctuation"),
        word: Word::Succeeds,
        input: || Input::Lexeme(Kind::Plus),
        expect: Expect::Value(Value::Token(Token::Punctuator)),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Lexeme(kind) => Ok(Value::Token(super::token_kind(kind))),
        Input::Operator(source) => {
            let arena = Allocator::new();
            let expr = Parser::new(&arena, source, SourceType::ts())
                .parse_expression()
                .map_err(|_error| Kind::Eof)?;
            Ok(Value::Effect(super::effect(AstKind::from_expression(
                &expr,
            ))))
        }
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
