//! Read Python grammar kinds and publish the worker's selected vocabulary.
use super::types;
use crate::domain::labels::interface::LabelsServicePort;
use crate::domain::nodes::types::Node;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

ryo_language::kinds!(@names pub, types);

/// Builds the ordered names under the registering worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, C, Q, L, W> {
    /// Ordered grammar field declarations.
    labels: L,
    /// The fixed names of all linked Python readers.
    fixed: W,
    /// Node encoder.
    cells: C,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<Q: TreeLookup, I: Instruments, C: Cells, L: LabelsServicePort, W: Copy + Into<FixedNames>>
    SyntaxService<I, C, Q, L, W>
{
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q, labels: L, fixed: W) -> Self {
        Self {
            labels,
            fixed,
            cells,
            lookup,
            instruments,
        }
    }
}

impl<Q: TreeLookup, I: Instruments, C: Cells, L: LabelsServicePort, W: Copy + Into<FixedNames>>
    SyntaxServicePort for SyntaxService<I, C, Q, L, W>
{
    fn node(&self, file: FileId, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.node)
            )
            .into(),
            || self.cells.node_id(file, at),
        )
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.kind)
            )
            .into(),
            || types::kind_name(types::kind_of(Element::from((table, at)).kind)),
        )
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.token_text)
            )
            .into(),
            || {
                if self.lookup.form_of(table, at) != ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = Element::from((table, at)).span;
                let (Ok(from), Ok(to)) = (
                    usize::try_from(u32::from(span.start)),
                    usize::try_from(u32::from(span.end)),
                ) else {
                    return ByteSlice::default();
                };
                let bytes = <&[u8]>::from(source);
                ByteSlice::from(bytes.get(from..to).unwrap_or_default())
            },
        )
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![<&str>::from(Node::Module).into()],
            node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
            kinds: kind_names(&self.instruments),
            fields: self.labels.names(),
            fixed: self.fixed.into(),
        }
    }
}
