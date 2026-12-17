//! Compare every Python reader with independent typed rows through the production walk.
use crate::fixtures::contract::{Key, Reading};
use crate::fixtures::reading;
use crate::fixtures::reading::{Cell, Expected};
use ryo_language::CatalogMembership;
use ryo_language::CellKind;
use ryo_language::ColumnNumber;
use ryo_language::RelationsItem;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::PartialRows;
use std::collections::{BTreeMap, BTreeSet};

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
pub(crate) fn check(source: Source, read: impl Fn(&str, &str) -> Reading) -> usize {
    check_extent(source, FillExtent::Asked, read)
}

/// Require the precise extent promised by the selected provider operation.
pub(crate) fn check_extent(
    source: Source,
    extent: FillExtent,
    read: impl Fn(&str, &str) -> Reading,
) -> usize {
    let complete = FactAnswer::Answered(extent);
    let (mut actual, mut expected) = match source {
        Source::Fixture(files, reference) => {
            let mut visits = files.iter().map(|&(name, text)| {
                let shown = format!("{}/{name}", reference.relation);
                let result = read(&shown, text);
                assert_eq!(result.answer, complete, "{shown}");
                result
            });
            let mut table = visits.next().expect("missing fixture input");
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
    reading::normalize_rows(actual.relation, &mut expected);
    reading::normalize_rows(actual.relation, &mut actual.rows);
    assert_eq!(actual.rows, expected, "{:?}", actual.relation);
    actual.rows.len()
}

/// One-based position in the independent catalog declaration.
#[derive(Clone, Copy)]
pub(crate) struct KeyPosition {
    /// Position of this column.
    pub(crate) ordinal: usize,
    /// Total declared columns.
    pub(crate) count: usize,
}

/// Probe every declared column with the distinct keys from independent expected rows.
/// Reassemble the answer before normalizing equivalence classes across different keys.
pub(crate) fn check_keys<Item>(
    source: &Source,
    read: impl Fn(&str, &str, Key<'_>, KeyPosition) -> Reading,
) where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let relation = Item::RELATION;
    assert!(!Item::KEYS.is_empty(), "{relation:?} has no keyed column");
    let columns = Item::COLUMNS;
    for (ordinal, name) in Item::KEYS.iter().enumerate() {
        let slot = KeyPosition {
            ordinal: ordinal + 1,
            count: Item::KEYS.len(),
        };
        let index = columns
            .iter()
            .position(|column| column == name)
            .expect("catalog key column");
        let column = ColumnNumber::from(u32::try_from(index).expect("column fits"));
        let kind = Item::KINDS[index];
        let check_file =
            |shown: &str, text: &str, mut expected: Vec<Vec<Cell>>, answer: FactAnswer| {
                let keys: BTreeSet<_> = expected.iter().map(|row| &row[index]).collect();
                let lookup = |value: &Cell| {
                    let result = read(shown, text, Key { column, value }, slot);
                    assert_eq!(result.relation, relation);
                    assert_eq!(result.answer, answer, "{shown} {name:?} {value:?}");
                    assert!(
                        result.rows.iter().all(|row| row[index] == *value),
                        "unrelated row for {shown} {name:?} {value:?}"
                    );
                    result.rows
                };
                let miss = absent_key(kind, &keys);
                assert!(
                    lookup(&miss).is_empty(),
                    "unexpected rows for {shown} {name:?} {miss:?}"
                );
                let mut actual: Vec<_> = keys.into_iter().flat_map(lookup).collect();
                reading::normalize_rows(relation, &mut expected);
                reading::normalize_rows(relation, &mut actual);
                assert_eq!(actual, expected, "{shown} {name:?}");
            };
        let complete = FactAnswer::Answered(FillExtent::Asked);
        match source {
            Source::Fixture(files, reference) => {
                assert!(!reference.rows.is_empty(), "{name:?} needs a pinned hit");
                let mut owners = BTreeMap::new();
                for &(file, text) in *files {
                    let shown = format!("{}/{file}", reference.relation);
                    assert!(
                        owners.insert(shown, (text, Vec::new())).is_none(),
                        "duplicate fixture path"
                    );
                }
                for row in &reference.rows {
                    let mut paths = row.iter().filter_map(|cell| {
                        if let Cell::File(path) = cell {
                            Some(path)
                        } else {
                            None
                        }
                    });
                    let owner = paths.next().expect("missing fixture path");
                    assert!(paths.next().is_none(), "ambiguous fixture path");
                    let (_, rows) = owners.get_mut(owner).expect("unmatched fixture path");
                    rows.push(row.clone());
                }
                for (shown, (text, rows)) in owners {
                    check_file(&shown, text, rows, complete.clone());
                }
            }
            Source::Sample(text, rows) => check_file("item.py", text, rows.clone(), complete),
            Source::Partial(text, evidence) => check_file(
                "item.py",
                text,
                Vec::new(),
                FactAnswer::Partial(evidence.clone()),
            ),
        }
    }
}

/// Select a gap in the independent rows. The reader also checks that a node exists.
fn absent_key(kind: CellKind, keys: &BTreeSet<&Cell>) -> Cell {
    let candidate = match kind {
        CellKind::Node => (0..=u32::MAX)
            .map(Cell::Node)
            .find(|cell| !keys.contains(cell))
            .expect("missing node"),
        CellKind::Symbol => Cell::Name("__absent_fixture_name__".to_owned()),
        CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => {
            panic!("unsupported catalog key kind {kind:?}")
        }
    };
    assert!(!keys.contains(&candidate));
    candidate
}
