//! Unit tests for the `fact_extraction` domain service.

use super::interface::{ExtractNote as _, FactExtraction as _};
use super::service::FactExtractionService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, FileId, Tree};

/// Scenarios exercising `FactExtractionService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Extracts project notes from a module declaration tree.
    ModuleNote,
}

/// Case table for `fact_extraction`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("extracts_declared_module_into_project_note"),
    word: Word::Succeeds,
    input: || Scenario::ModuleNote,
    expect: Expect::Value("clean,1"),
}];

/// Runs one `fact_extraction` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::ModuleNote => {
            let piece = crate::scripted_tree!(SourceFile {
                Module {
                    ModKw("mod"),
                    Whitespace(" "),
                    Name { Ident("a") },
                    Semicolon(";"),
                },
            });
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let note = FactExtractionService
                .extractor(crate::fixtures::contract::QuietKit)
                .note_of(&tree);
            let cleanliness = if note.clean.0 { "clean" } else { "broken" };
            Box::leak(format!("{cleanliness},{}", note.declared.len()).into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
