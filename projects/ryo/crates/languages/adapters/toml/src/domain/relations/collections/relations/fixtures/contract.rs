//! Checks the complete answer returned by a provider item fill.
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contract::{Cell, Point};
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillSummary;
use ryo_language::ByteSpan;
use ryo_language::CatalogMembership;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Missing;
use ryo_language::Offset;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::TermsServicePort;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::Value;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::FillerSentence;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;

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
    pub(crate) fn fixture(path: &'static str, bytes: &'static [u8]) -> Self {
        let expected = crate::fixtures::stated_relations()
            .into_iter()
            .find(|expected| {
                path.split_once('/')
                    .is_some_and(|(folder, _)| folder == expected.relation)
            })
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

    /// A malformed value can leave rows behind and report that others may be missing.
    pub(crate) fn partial(mut self, cause: &str) -> Self {
        self.answer = FactAnswer::Partial(PartialRows {
            origin: PartialOrigin::Unspecified,
            cause: FillerSentence::from(cause.to_owned()),
            missing: Missing::Any,
        });
        self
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
        Point {
            line: u32::try_from(line).expect("line overflow"),
            column: u32::try_from(column).expect("column overflow"),
        }
    }
}

/// An independent decoder shared by all cells in one fixture.
struct Decoder<'a, C, T> {
    /// Source metadata for file and span decoding.
    source: &'a Source,
    /// Provider-independent catalog encoding.
    cells: C,
    /// Symbol vocabulary.
    terms: T,
}
impl<C: CellsServicePort, T: TermsServicePort> Decoder<'_, C, T> {
    /// Decode one cell from the worker's real dictionary and the file's source bytes.
    fn cell(&self, kind: CellKind, word: CellWord, lookup: &Dictionary, preorder: &[u32]) -> Cell {
        match self.cells.decode(kind, word) {
            Value::Node(id) => {
                let position = u32::from(self.cells.node_position(id));
                // Diagnostics occupy a separate namespace above the syntax positions.
                if position & 0x8000_0000 != 0 {
                    return Cell::Node(position);
                }
                let index = usize::try_from(position).unwrap_or(usize::MAX);
                let number = preorder.get(index).copied().unwrap_or(u32::MAX);
                assert_ne!(number, u32::MAX, "node outside the syntax tree");
                Cell::Node(number)
            }
            Value::Symbol(symbol) => self.symbol_cell(symbol, lookup),
            Value::Name(_) => panic!("unexpected name cell in a file relation"),
            Value::File(FileId::NO_FILE) => Cell::File(String::new()),
            Value::File(id) => {
                assert_eq!(id, FileId::from(0_u32));
                Cell::File(self.source.path.to_owned())
            }
            Value::Span(ByteSpan::NO_SPAN) => Cell::Unlocated,
            Value::Span(span) => {
                Cell::Span(self.source.point(span.start), self.source.point(span.end))
            }
            Value::Number(number) => Cell::Number(number),
            Value::Flag(flag) => Cell::Flag(flag == Flag::Raised),
        }
    }

    /// Resolve both catalog terms and file-specific dictionary entries.
    fn symbol_cell(&self, symbol: Symbol, lookup: &Dictionary) -> Cell {
        if symbol == Symbol::NO_SYMBOL {
            return Cell::Name(String::new());
        }
        if let Some(term) = self
            .terms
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
}

/// Compare every cell in catalog column order and retain duplicate rows during sorting.
pub(crate) fn check_with(
    mut source: Source,
    kinds: &[CellKind],
    read: impl FnOnce(&str, &[u8]) -> FillSummary,
) -> usize {
    let actual = read(source.path, source.bytes);
    assert_eq!(actual.answer, source.answer, "{}", source.path);
    let decoder = Decoder {
        source: &source,
        cells: ryo_provider_fixtures::cells(QuietKit),
        terms: ryo_provider_fixtures::terms(QuietKit),
    };
    let columns = actual.sink.columns;
    assert_eq!(columns.len(), kinds.len());
    let count = columns.first().map_or(0, Vec::len);
    let mut rows = vec![Vec::new(); count];
    for (&kind, column) in kinds.iter().zip(columns) {
        assert_eq!(column.len(), rows.len(), "{}", source.path);
        for (row, word) in rows.iter_mut().zip(column) {
            row.push(decoder.cell(kind, word, &actual.lookup, &actual.preorder));
        }
    }
    rows.sort();
    source.rows.sort();
    assert_eq!(rows, source.rows, "{}", source.path);
    rows.len()
}
