//! Verify the TOML walk provider use case and public factory.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface_test;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::{NameText, SyntaxAcceptance};

type Input = (&'static str, &'static [u8]);
type Value = usize;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("walks_valid_toml_document"),
        word: Word::Succeeds,
        input: || {
            (
                "Cargo.toml",
                b"name = \"demo\"\n[package]\nversion = \"1.0\"\n",
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("refuses_unrecognized_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello\n"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let provider = crate::factory::new(QuietKit);
    let grammar = provider.grammar();
    assert_ne!(grammar.grammar.len(), 0);
    let (status, children) = interface_test::open_and_count_children(
        &provider,
        NameText::from(file),
        ByteSlice::from(source),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    Ok(children)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
