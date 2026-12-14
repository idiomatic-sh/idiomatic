//! Unit tests for the `fact_notes` service.

use super::interface::FactNotesServicePort;
use super::types::{DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::syntax_files::with_file;
use ryo_language::ByteSlice;

type Input = &'static str;
type Value = usize;
type Failure = ();

/// Case rows checking static import note extraction from walked syntax files.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_without_imports_yields_zero_notes"),
        word: Word::Succeeds,
        input: || "x = 1\n",
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("static_import_and_from_import_yield_two_notes"),
        word: Word::Succeeds,
        input: || "import pkg.mod\nfrom .sub import item\n",
        expect: Expect::Value(2_usize),
    },
];

/// Parses `source` and extracts import notes via `FactNotesService::noted_walk`.
fn subject(source: Input) -> usize {
    let mut count = 0_usize;
    with_file(source, &mut |syntax| {
        let note = super::factory::new(
            crate::domain::node::service::NodeService,
            crate::fixtures::contract::QuietKit,
        )
        .noted_walk(syntax, syntax.table, ByteSlice::from(source.as_bytes()));
        let valid_forms = note
            .imports
            .iter()
            .all(|entry| matches!(entry.form, ImportForm::Module | ImportForm::Name));
        count = if valid_forms {
            note.imports.len()
        } else {
            usize::MAX
        };
    });
    count
}

/// Check the complete alias and its source coordinates.
fn check(service: &impl FactNotesServicePort) {
    let source = "import pkg.mod\n";
    with_file(source, &mut |syntax| {
        assert_eq!(
            service.noted_walk(syntax, syntax.table, ByteSlice::from(source.as_bytes())),
            Note {
                imports: vec![ImportNote {
                    form: ImportForm::Module,
                    level: Level(0),
                    path: DottedPath("pkg.mod".into()),
                    start: ryo_language::Offset::from(7),
                    end: ryo_language::Offset::from(14),
                    text: ImportSpelling("pkg.mod".into()),
                }],
            }
        );
    });
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::domain::node::service::NodeService,
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
