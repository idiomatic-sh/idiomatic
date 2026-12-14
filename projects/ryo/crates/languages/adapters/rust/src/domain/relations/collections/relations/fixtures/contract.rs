//! Unit assertions for items read through the Rust walk.

use crate::fixtures::decode::Cell;
use crate::fixtures::reading::SHOWN;

/// A reference file with independent typed rows, or a short boundary example.
#[derive(Debug)]
pub(crate) enum Source {
    /// Name of the fixture directory and its Rust source.
    Fixture(&'static str, &'static str),
    /// A sample with no rows.
    Sample(&'static str),
    /// A local example and its independently specified rows.
    Example(&'static str, Vec<Vec<Cell>>),
}

/// Require the worker to produce every expected cell at its own measurement point.
pub(crate) fn check(
    input: Source,
    read: impl FnOnce(&str, &'static str) -> Vec<Vec<Cell>>,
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
        Source::Example(source, rows) => (SHOWN.to_owned(), source, rows),
    };
    expected.sort();
    let rows = read(&path, source);
    assert_eq!(rows, expected, "{path}");
    rows.len()
}
