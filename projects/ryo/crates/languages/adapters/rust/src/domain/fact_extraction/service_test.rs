//! Unit tests for the `fact_extraction` domain service.

use super::interface::FactExtraction as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, FileId, Tree};

/// Scenarios exercising `FactExtractionService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Substitute the token decoder used by the syntax reader.
    Injected,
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

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_path_uses_the_injected_decoder"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("extracts_declared_module_into_project_note"),
        word: Word::Succeeds,
        input: || Scenario::ModuleNote,
        expect: Expect::Value("clean,1"),
    },
];

/// Runs one `fact_extraction` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Injected => module_path_uses_the_injected_decoder(),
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
            let note = crate::note_extractor(
                ryo_language::ElementReadsService,
                crate::fixtures::contract::QuietKit,
            )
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

fn module_path_uses_the_injected_decoder() -> Value {
    use crate::fixtures::{contract::QuietKit, decode::RewrittenText};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let piece = crate::scripted_tree!(SourceFile {
        Module {
            Attr { Pound("#"), LBrack("["), KeyValueMeta { Path { Ident("path") }, Eq("="), Literal { String("\"original.rs\"") } }, RBrack("]") },
            ModKw("mod"), Whitespace(" "),Name{Ident("a")},Semicolon(";")
        }
    });
    let (elements, _symbols, text) = table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = AtomicUsize::new(0);
    let grammar = crate::fixtures::kinds::GrammarProbe::default();
    let swapped = super::service::FactExtractionService::new(
        ryo_language::ElementReadsService,
        RewrittenText(&count),
        grammar.clone(),
        QuietKit,
    );
    let note = swapped.note_of(&tree);
    assert!(grammar.decoded.load(Ordering::Relaxed) > 0);
    assert!(grammar.encoded.load(Ordering::Relaxed) > 0);
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert_eq!(
        note.declared
            .first()
            .and_then(|item| item.path.as_ref())
            .map(|path| path.0.as_str()),
        Some("selected.rs")
    );
    "selected"
}
