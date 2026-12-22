//! Unit tests for the `fact_extraction` domain service.
use super::interface::FactExtractionServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{DeclaredNote, Note, NoteFlag, NoteName, NotePath};
use crate::domain::file_view::types::RustTree;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::decode::{Change, Selected};
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::script;
use crate::outbound::syntax::fixtures::script::Piece;
use ryo_language::FileId;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
            let (elements, _symbols, text) = script::table_of(&piece);
            let tree = RustTree {
                elements: elements.as_ref(),
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let note = super::factory::new(QuietKit, crate::fixtures::contracts::columns(QuietKit))
                .note_of(&tree);
            let cleanliness = if note.clean.0 { "clean" } else { "broken" };
            Box::leak(format!("{cleanliness},{}", note.declared.len()).into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    malformed_module_path_keeps_each_original_byte();
    let kit = CountingKit {
        point: Some("ryo_rust::domain::fact_extraction::service::NoteExtractor.note_of".into()),
        ..CountingKit::default()
    };
    check(&super::factory::new(
        kit.clone(),
        crate::fixtures::contracts::columns(QuietKit),
    ));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn module_path_uses_the_injected_decoder() -> Value {
    let piece = module_with_path();
    let (elements, _symbols, text) = script::table_of(&piece);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = Arc::new(AtomicUsize::new(0));
    let swapped = super::factory::new(
        QuietKit,
        Selected(
            crate::fixtures::contracts::columns(QuietKit),
            Change::Text(Arc::clone(&count)),
        ),
    );
    let note = swapped.note_of(&tree);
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

fn module_with_path() -> Piece {
    crate::scripted_tree!(SourceFile {
        Module {
            Attr { Pound("#"), LBrack("["), KeyValueMeta { Path { Ident("path") }, Eq("="), Literal { String("\"original.rs\"") } }, RBrack("]") },
            ModKw("mod"), Whitespace(" "),Name{Ident("a")},Semicolon(";")
        }
    })
}

fn check(service: &impl FactExtractionServicePort) {
    let (elements, _symbols, text) = script::table_of(&module_with_path());
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let expected = Note {
        clean: NoteFlag(true),
        declared: vec![DeclaredNote {
            around: Vec::new(),
            name: NoteName("a".into()),
            inline: NoteFlag(false),
            path: Some(NotePath("original.rs".to_owned())),
            test_only: NoteFlag(false),
            exported: NoteFlag(false),
        }],
        written: Vec::new(),
    };
    assert_eq!(service.note_of(&tree), expected);
}

fn malformed_module_path_keeps_each_original_byte() {
    let (elements, _, text) = script::table_of(&module_with_path());
    let mut raw = text.into_bytes();
    let start = raw
        .iter()
        .position(|byte| *byte == b'"')
        .expect("path literal")
        + 1;
    raw[start..start + 2].copy_from_slice(&[0xff, 0xfe]);
    let validated = ValidatedSource::from(ByteSlice::from(raw.as_slice()));
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(&validated),
        file: FileId::from(0),
    };
    let note =
        super::factory::new(QuietKit, crate::fixtures::contracts::columns(QuietKit)).note_of(&tree);
    assert_eq!(
        note.declared[0].path,
        Some(NotePath("\x01\x01iginal.rs".to_owned()))
    );
}
