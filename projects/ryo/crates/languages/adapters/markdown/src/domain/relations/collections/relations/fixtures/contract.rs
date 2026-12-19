//! What every item of the `relations` collection must pass: the relation belongs to the catalog.
use crate::fixtures::contract::{Cell, Point, QuietKit};
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillSummary;
use ryo_language::ByteSpan;
use ryo_language::CatalogMembership;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Offset;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::Value;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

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
        Item::RELATION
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
    pub(crate) fn fixture(relation: Relation, path: &'static str, bytes: &'static [u8]) -> Self {
        let expected = crate::fixtures::stated_relations()
            .into_iter()
            .find(|expected| expected.relation == relation)
            .expect("missing typed reference");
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

    /// Decode one cell from the worker's real dictionary and the file's source bytes.
    fn cell(&self, kind: CellKind, word: CellWord, lookup: &Dictionary, preorder: &[u32]) -> Cell {
        match ryo_provider_fixtures::cells(QuietKit).decode(kind, word) {
            Value::Node(id) => {
                let position = u32::from(ryo_provider_fixtures::cells(QuietKit).node_position(id));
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
            Value::File(FileId::NO_FILE) => Cell::File(String::new()),
            Value::File(id) => {
                assert_eq!(id, FileId::from(0_u32));
                Cell::File(self.path.to_owned())
            }
            Value::Span(ByteSpan::NO_SPAN) => panic!("unexpected unlocated span"),
            Value::Span(span) => Cell::Span(self.point(span.start), self.point(span.end)),
            Value::Number(number) => Cell::Number(i64::from(number)),
            Value::Flag(flag) => Cell::Flag(flag == Flag::Raised),
        }
    }

    /// Fixture coordinates use one-based lines and byte columns.
    fn point(&self, offset: Offset) -> Point {
        let end = usize::try_from(u32::from(offset)).expect("offset exceeds address space");
        let prefix = self.bytes.get(..end).expect("span outside source");
        let line = prefix.split(|byte| *byte == b'\n').count();
        let column = prefix
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(end + 1, |start| end - start);
        Point { line, column }
    }
}

/// Resolve both catalog terms and file-specific dictionary entries.
fn symbol_cell(symbol: Symbol, lookup: &Dictionary) -> Cell {
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = ryo_provider_fixtures::terms(QuietKit)
        .declared_terms()
        .find(|term| term.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    let bytes = <&[u8]>::from(TextBytes::from(&lookup[TextId::from(u32::from(symbol))]));
    Cell::Name(
        std::str::from_utf8(bytes)
            .expect("invalid dictionary text")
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
            row.push(source.cell(kind, CellWord::from(word), &actual.lookup, &actual.preorder));
        }
    }
    rows.sort();
    source.rows.sort();
    assert_eq!(rows, source.rows, "{}", source.path);
    rows.len()
}

/// Compare measured production rows with the complete typed relation fixture.
pub(crate) fn measured<Item>(
    name: &'static str,
    calls: u64,
    path: &'static str,
    source: &'static [u8],
) -> usize
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let point = PointProbe::new(name);
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    check_with(
        Source::fixture(Item::RELATION, path, source),
        Item::KINDS,
        |shown, bytes| {
            point
                .verify_calls(calls, || reader.read_at::<Item>(shown, bytes))
                .expect("exact service calls on the worker")
        },
    )
}
