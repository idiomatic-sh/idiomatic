//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no ports. It moves about a file's
//! syntax tree: a position is an element of the table; its kind is a node, a token or an extra, by the standards' names.

use super::types::{Kind, kind_name, kind_of, kinds};
use crate::domain::nodes::types::Category;

use crate::domain::labels::interface::{Labels as _, OrderedFieldNames as _};
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments, NameText, NodeId, Position};
ryo_language::kinds!(@names pub);

/// The standard's category of a kind; `Other` for a token or an extra.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn category_of(kind: Kind) -> Category {
    match kind {
        Kind::Node(each) => Category::from(each),
        Kind::Token(_) | Kind::Extra(_) => Category::Other,
    }
}
/// Builds the ordered names under the registering worker's instruments.
#[derive(Clone)]
pub(super) struct SyntaxService<I, C, Q> {
    /// Encoder selected for this provider.
    /// Ordered grammar field declarations.
    labels: crate::domain::labels::service::LabelsService,
    /// The fixed names of all linked Python readers.
    fixed: fn() -> ryo_language::FixedNames,
    /// Node encoder.
    cells: C,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<Q: ryo_language::TreeLookup, I: Instruments, C: ryo_language::Cells> SyntaxService<I, C, Q> {
    /// Bind the registering worker.
    pub(super) const fn new(
        instruments: I,
        cells: C,
        lookup: Q,
        labels: crate::domain::labels::service::LabelsService,
        fixed: fn() -> ryo_language::FixedNames,
    ) -> Self {
        Self {
            labels,
            fixed,
            cells,
            lookup,
            instruments,
        }
    }
}

impl<Q: ryo_language::TreeLookup, I: Instruments, C: ryo_language::Cells> SyntaxServicePort
    for SyntaxService<I, C, Q>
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
            || kind_name(kind_of(ryo_language::Element::from((table, at)).kind)),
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
                if self.lookup.form_of(table, at) != ryo_language::ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = ryo_language::Element::from((table, at)).span;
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

    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: self.labels.vocabulary(&self.instruments).names(),
            fixed: (self.fixed)(),
        }
    }
}
