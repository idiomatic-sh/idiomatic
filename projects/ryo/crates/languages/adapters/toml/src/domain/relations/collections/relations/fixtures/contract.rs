//! Checks the complete answer returned by a provider item fill.

use crate::fixtures::contract::{Cell, Point};
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillSummary;
use ryo_language::{
    CatalogMembership, CellKind, CellWord, Cells as _, CellsService, FactAnswer, FillExtent, Flag,
    FrozenDictionary, Lookup as _, NO_FILE, NO_SYMBOL, Offset, RelationsItem, Symbol, Terms as _,
    TermsService, TextId, Value,
};

/// The selected item must fully answer the requested columns of its sample.
pub(crate) fn check<Item>(answer: &FactAnswer)
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    assert_eq!(
        answer,
        &FactAnswer::Answered(FillExtent::Asked),
        "{:?}: incomplete item fill",
        Item::relation()
    );
}

/// A file and the complete answer expected for the selected relation.
pub(crate) struct Source {
    /// Path as it appears in file cells.
    path: &'static str,
    /// Raw bytes, including malformed encoding in diagnostic examples.
    bytes: &'static [u8],
    /// Independently specified cell values.
    rows: Vec<Vec<Cell>>,
    /// Expected coverage, including any partial reason and scope.
    answer: FactAnswer,
}

impl Source {
    /// Load the typed reference already used by the provider's conformance tests.
    pub(crate) fn fixture(path: &'static str, bytes: &'static [u8]) -> Self {
        let expected = crate::fixtures::stated_relations()
            .into_iter()
            .find(|expected| {
                path.split_once('/')
                    .is_some_and(|(folder, _)| folder == expected.relation)
            })
            .unwrap_or_else(|| panic!("missing typed reference for {path}"));
        Self {
            path,
            bytes,
            rows: expected.rows,
            answer: FactAnswer::Answered(FillExtent::Asked),
        }
    }

    /// A boundary case with its own literal rows.
    pub(crate) fn sample(bytes: &'static [u8], rows: Vec<Vec<Cell>>) -> Self {
        Self {
            path: SHOWN,
            bytes,
            rows,
            answer: FactAnswer::Answered(FillExtent::Asked),
        }
    }

    /// A malformed value can leave rows behind and report that others may be missing.
    pub(crate) fn partial(mut self, cause: &str) -> Self {
        self.answer = FactAnswer::Partial(ryo_language::PartialRows {
            cause: ryo_language::FillerSentence::from(cause.to_owned()),
            missing: ryo_language::Missing::Any,
        });
        self
    }

    /// Decode one cell from the worker's real dictionary and the file's source bytes.
    fn cell(
        &self,
        kind: CellKind,
        word: CellWord,
        lookup: &FrozenDictionary,
        preorder: &[u32],
    ) -> Cell {
        match CellsService.decode(kind, word) {
            Value::Node(id) => {
                let position = u32::from(CellsService.node_position(id));
                // Diagnostics occupy a separate namespace above the syntax positions.
                if position & 0x8000_0000 != 0 {
                    return Cell::Node(position);
                }
                let index = usize::try_from(position).unwrap_or(usize::MAX);
                let number = preorder.get(index).copied().unwrap_or(u32::MAX);
                assert_ne!(number, u32::MAX, "node outside the syntax tree");
                Cell::Node(number)
            }
            Value::Symbol(symbol) => symbol_cell(symbol, lookup),
            Value::Name(_) => panic!("unexpected name cell in a file relation"),
            Value::File(NO_FILE) => Cell::File(String::new()),
            Value::File(id) => {
                assert_eq!(id, ryo_language::FileId::from(0_u32));
                Cell::File(self.path.to_owned())
            }
            Value::Span(ryo_language::NO_SPAN) => Cell::Unlocated,
            Value::Span(span) => Cell::Span(self.point(span.start), self.point(span.end)),
            Value::Number(number) => Cell::Number(number),
            Value::Flag(flag) => Cell::Flag(flag == Flag::Raised),
        }
    }

    /// Fixture coordinates use one-based lines and byte columns.
    fn point(&self, offset: Offset) -> Point {
        let end = usize::try_from(u32::from(offset))
            .unwrap_or_else(|_| panic!("offset exceeds address space"));
        let prefix = self
            .bytes
            .get(..end)
            .unwrap_or_else(|| panic!("span outside source at {end}"));
        let line = prefix.split(|byte| *byte == b'\n').count();
        let column = prefix
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(end + 1, |start| end - start);
        Point {
            line: u32::try_from(line).unwrap_or_else(|_| panic!("line overflow")),
            column: u32::try_from(column).unwrap_or_else(|_| panic!("column overflow")),
        }
    }
}

/// Resolve both catalog terms and file-specific dictionary entries.
fn symbol_cell(symbol: Symbol, lookup: &FrozenDictionary) -> Cell {
    if symbol == NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = TermsService
        .declared_terms()
        .find(|term| term.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    let bytes = <&[u8]>::from(lookup.text(TextId::from(u32::from(symbol))));
    Cell::Name(
        std::str::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("invalid dictionary text: {error}"))
            .to_owned(),
    )
}

/// Compare every cell in catalog column order and retain duplicate rows during sorting.
pub(crate) fn check_with(
    mut source: Source,
    kinds: &[CellKind],
    read: impl FnOnce(&str, &[u8]) -> FillSummary,
) -> usize {
    let actual = read(source.path, source.bytes);
    assert_eq!(actual.answer, source.answer, "{}", source.path);
    let columns = actual.sink.columns;
    assert_eq!(columns.len(), kinds.len());
    let count = columns.first().map_or(0, Vec::len);
    let mut rows = vec![Vec::new(); count];
    for (&kind, column) in kinds.iter().zip(columns) {
        assert_eq!(column.len(), rows.len(), "{}", source.path);
        for (row, word) in rows.iter_mut().zip(column) {
            row.push(source.cell(kind, word, &actual.lookup, &actual.preorder));
        }
    }
    rows.sort();
    source.rows.sort();
    assert_eq!(rows, source.rows, "{}", source.path);
    rows.len()
}
