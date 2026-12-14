//! Check `static_import` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::StaticImport;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_import_populated"),
        word: Word::Succeeds,
        input: || "package p\nimport \"fmt\"\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("static_import_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::static_import::item::",
        stringify!(StaticImportItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check(
        &point
            .verify_once(|| {
                reader.fixture::<StaticImport>(
                    "static_import/input.go",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/static_import/input.go"
                    ),
                )
            })
            .expect("one worker fill"),
        "static_import",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<StaticImport>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
