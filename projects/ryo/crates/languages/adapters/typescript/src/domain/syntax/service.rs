//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and classifies comments.
use super::constants::{DOC_OPEN, EMPTY_BLOCK};
use super::types;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{
    ByteSlice, Cells, Element, ElementForm, FieldNames, FileColumns, FileId, FixedNames, Flag,
    Instruments, NameText, NodeId, Position, TreeLookup, WalkVocabulary,
};

ryo_language::kinds!(@names pub, types);

/// Whether a comment written as `raw` is documentation.
#[must_use = "returns whether the comment is documentation"]
pub(crate) fn documentation_of(raw: NameText<'_>) -> Flag {
    let raw = <&str>::from(raw);
    if raw.starts_with(DOC_OPEN) && raw != EMPTY_BLOCK {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
#[must_use = "returns whether the syntax flag is raised"]
pub(crate) fn syntax_flag(flag: NameText<'_>) -> Flag {
    if <&str>::from(flag) == super::constants::RAISED_FLAG {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Builds the ordered names under the registering worker's instruments.
pub(super) struct SyntaxService<I, C, Q, K> {
    /// Encoder selected for this provider.
    cells: C,
    /// Field vocabulary from the selected classifier.
    fields: K,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<K: Fn() -> FieldNames, Q: TreeLookup, I: Instruments, C: Cells> SyntaxService<I, C, Q, K> {
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q, fields: K) -> Self {
        Self {
            cells,
            fields,
            lookup,
            instruments,
        }
    }
}

impl<K: Fn() -> FieldNames, Q: TreeLookup, I: Instruments, C: Cells> SyntaxServicePort
    for SyntaxService<I, C, Q, K>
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
            kinds: kind_names(&self.instruments),
            fields: (self.fields)(),
            fixed: FixedNames(Vec::new()),
        }
    }
}
