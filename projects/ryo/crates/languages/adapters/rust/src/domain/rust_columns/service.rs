//! Read published positions without a second tree or a token bitset.
use super::interface::RustColumnsServicePort;
use crate::domain::spelling::types::RustSpelling;
use crate::domain::syntax::types::LiteralBuffer;
use crate::domain::syntax::types::Repaired;
use crate::domain::syntax::types::{
    DecodedLiteral, LexemeText, LiteralDecoder, LiteralInput, LiteralValue,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ValidatedSource;
use ryo_language::{
    Element, ElementForm, FileColumns, FileSummary, Instruments, KindBits, Offset, PointName,
    Position, PropertyId, PropertyText, TreeLookupServicePort,
};
use std::borrow::Cow;

#[derive(Clone)]
/// Rust grammar reads over the numbered file.
pub(super) struct RustColumnsService<I, L> {
    /// Measure reads on the selected worker.
    instruments: I,
    /// Canonical tree lookup policy.
    lookup: L,
    /// Rust string value decoder.
    decode: LiteralDecoder,
}
impl<I: Instruments, L> RustColumnsService<I, L> {
    /// Bind one set of worker policies.
    pub(super) const fn new(instruments: I, lookup: L, decode: LiteralDecoder) -> Self {
        Self {
            instruments,
            lookup,
            decode,
        }
    }
}
impl<I: Instruments, L: TreeLookupServicePort> RustColumnsServicePort for RustColumnsService<I, L> {
    fn children<'a>(
        &self,
        file: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        Element::from((file, parent)).children.iter().copied()
    }
    fn own_end(&self, file: &FileColumns) -> Position {
        FileSummary::from(file).own_end
    }
    fn positions(&self, file: &FileColumns) -> impl Iterator<Item = Position> + use<I, L> {
        (0..u32::from(self.own_end(file))).map(Position::from)
    }
    fn kind_at(&self, file: &FileColumns, at: Position) -> KindBits {
        Element::from((file, at)).kind
    }
    fn parent_at(&self, file: &FileColumns, at: Position) -> Position {
        Element::from((file, at)).parent
    }
    fn start_at(&self, file: &FileColumns, at: Position) -> Offset {
        Element::from((file, at)).span.start
    }
    fn end_at(&self, file: &FileColumns, at: Position) -> Offset {
        Element::from((file, at)).span.end
    }
    fn form(&self, file: &FileColumns, at: Position) -> ElementForm {
        self.lookup.form_of(file, at)
    }
    fn first_token(&self, file: &FileColumns, at: Position) -> RustSpelling {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustColumnsService.first_token)
        )));
        self.children(file, at)
            .find(|&child| self.form(file, child) == ElementForm::Token)
            .map_or(RustSpelling::Missing, |child| {
                RustSpelling::Source(Element::from((file, child)).span)
            })
    }
    fn decoded<'a>(
        &self,
        file: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
        buffer: &'a mut LiteralBuffer,
    ) -> DecodedLiteral<'a> {
        let span = Element::from((file, at)).span;
        let source = ValidatedSource::from(source);
        match Repaired::from((&source, span)).0 {
            Cow::Borrowed(written) => {
                match (self.decode)(LiteralInput(LexemeText(written), buffer)) {
                    Some(value) => DecodedLiteral::Value(value),
                    None => DecodedLiteral::Missing,
                }
            }
            Cow::Owned(written) => {
                match (self.decode)(LiteralInput(LexemeText(&written), buffer)) {
                    Some(value) => {
                        DecodedLiteral::Value(LiteralValue(Cow::Owned(value.0.into_owned())))
                    }
                    None => DecodedLiteral::Missing,
                }
            }
        }
    }
    fn property<'a>(
        &self,
        file: &'a FileColumns,
        at: Position,
        id: PropertyId,
    ) -> PropertyText<'a> {
        self.lookup.property_of(file, at, id)
    }
}
