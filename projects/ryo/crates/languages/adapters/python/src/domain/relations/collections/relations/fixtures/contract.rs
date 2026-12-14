//! Compare every Python reader with independent typed rows through the production walk.

use crate::fixtures::contract::Reading;
use crate::fixtures::reading::{Cell, Expected, normalize_rows};
use ryo_language::{FactAnswer, FillExtent, PartialRows};

/// A captured fixture or a boundary with its independently specified result.
pub(crate) enum Source {
    /// All source files contributing to one pinned table.
    Fixture(&'static [(&'static str, &'static str)], Expected),
    /// One complete table for a small local example.
    Sample(&'static str, Vec<Vec<Cell>>),
    /// An incomplete source with no rows and a specific cause and scope.
    Partial(&'static str, PartialRows),
}

/// Assert the answer for every file and compare complete tables without dropping duplicates.
pub(crate) fn check(read: impl Fn(&str, &str) -> Reading, source: Source) -> usize {
    let complete = FactAnswer::Answered(FillExtent::Asked);
    let (mut actual, mut expected) = match source {
        Source::Fixture(files, reference) => {
            let mut visits = files.iter().map(|&(name, text)| {
                let shown = format!("{}/{name}", reference.relation);
                let result = read(&shown, text);
                assert_eq!(result.answer, complete, "{shown}");
                result
            });
            let mut table = visits
                .next()
                .unwrap_or_else(|| panic!("missing fixture input"));
            for result in visits {
                assert_eq!(result.relation, table.relation);
                table.rows.extend(result.rows);
            }
            (table, reference.rows)
        }
        Source::Sample(text, rows) => {
            let result = read("item.py", text);
            assert_eq!(result.answer, complete);
            (result, rows)
        }
        Source::Partial(text, evidence) => {
            let result = read("item.py", text);
            assert_eq!(result.answer, FactAnswer::Partial(evidence));
            (result, Vec::new())
        }
    };
    normalize_rows(actual.relation, &mut expected);
    normalize_rows(actual.relation, &mut actual.rows);
    assert_eq!(actual.rows, expected, "{:?}", actual.relation);
    actual.rows.len()
}
