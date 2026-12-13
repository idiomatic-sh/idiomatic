//! Unit tests for the `fact_notes` service.

use super::interface::FactNotes as _;
use super::service::FactNotesService;
use super::types::ImportForm;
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
        let note = FactNotesService::new(
            crate::python_nodes(&crate::fixtures::contract::QuietKit),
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

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
