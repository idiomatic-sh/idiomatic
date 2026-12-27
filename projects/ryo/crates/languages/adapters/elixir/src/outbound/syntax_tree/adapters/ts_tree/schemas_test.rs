//! Unit tests for `ts_tree::schemas` offset conversion and Elixir grammar tables.

use super::schemas;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use ryo_language::Offset;
use tree_sitter::Language;

#[derive(Clone, Copy, Debug)]
enum Given {
    OffsetClamp,
    OperatorFieldMapped,
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Offset(Offset),
    FieldMapped(bool),
}

type Input = Given;
type Value = Seen;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("to_offset_converts_byte_positions"),
        word: Word::Succeeds,
        input: || Given::OffsetClamp,
        expect: Expect::Value(Seen::Offset(Offset(42_u32))),
    },
    Case {
        name: CaseName("grammar_tables_map_operator_field"),
        word: Word::Succeeds,
        input: || Given::OperatorFieldMapped,
        expect: Expect::Value(Seen::FieldMapped(true)),
    },
];

fn subject(input: Given) -> Seen {
    match input {
        Given::OffsetClamp => Seen::Offset(schemas::to_offset(42_usize)),
        Given::OperatorFieldMapped => {
            let lang = Language::new(tree_sitter_elixir::LANGUAGE);
            let tables = schemas::build_tables(&lang);
            Seen::FieldMapped(tables.ts_field_id_for(Field::Operator) != 0_u16)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
