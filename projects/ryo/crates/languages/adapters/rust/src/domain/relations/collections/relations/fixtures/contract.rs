//! Unit assertions for items read through the Rust walk.

use crate::fixtures::contract::{ScopeExpectedRow, expected_rows, file, node, span};
use crate::fixtures::decode::Cell;
use crate::fixtures::reading::SHOWN;

/// A reference file with independent typed rows, or a short boundary example.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source {
    /// Name of the fixture directory and its Rust source.
    Fixture(&'static str, &'static str),
    /// A sample with no rows.
    Sample(&'static str),
    /// A comment-only file whose module covers its entire source.
    Module,
}

/// Require the worker to produce every expected cell at its own measurement point.
pub(crate) fn check(
    input: Source,
    read: impl Fn(&str, &'static str, &'static str) -> Vec<Vec<Cell>>,
    point: &'static str,
) -> usize {
    let (path, source, mut expected) = match input {
        Source::Fixture(folder, source) => {
            let reference = crate::fixtures::stated_relations()
                .into_iter()
                .find(|reference| reference.relation == folder)
                .expect("typed reference rows for each relation");
            (format!("{folder}/input.rs"), source, reference.rows)
        }
        Source::Sample(source) => (SHOWN.to_owned(), source, Vec::new()),
        Source::Module => (
            SHOWN.to_owned(),
            "// no declarations",
            expected_rows(&[ScopeExpectedRow {
                parent: node(0),
                child: node(0),
                file: file(SHOWN),
                span: span((1, 1), (1, 19)),
            }])
            .rows,
        ),
    };
    expected.sort();
    let rows = read(&path, source, point);
    assert_eq!(rows, expected, "{path}");
    rows.len()
}
