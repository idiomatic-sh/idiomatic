//! Rust grammar access to the canonical syntax columns.
use crate::domain::spelling::types::RustSpelling;
use crate::domain::syntax::types::LiteralBuffer;
use crate::domain::syntax::types::LiteralValue;
use ryo_language::author::types::ByteSlice;
use ryo_language::{
    ElementForm, FileColumns, KindBits, Offset, Position, PropertyId, PropertyText,
};

/// Read mixed children and spellings directly on a numbered file.
pub(crate) trait RustColumnsServicePort {
    /// Direct children in grammar order.
    fn children<'a>(
        &self,
        file: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Position after the outer file.
    fn own_end(&self, file: &FileColumns) -> Position;
    /// All positions in the outer file.
    fn positions(&self, file: &FileColumns) -> impl Iterator<Item = Position> + use<Self>;
    /// Grammar kind at a position.
    fn kind_at(&self, file: &FileColumns, at: Position) -> KindBits;
    /// Parent or the root itself.
    fn parent_at(&self, file: &FileColumns, at: Position) -> Position;
    /// First source byte.
    fn start_at(&self, file: &FileColumns, at: Position) -> Offset;
    /// Exclusive end byte.
    fn end_at(&self, file: &FileColumns, at: Position) -> Offset;
    /// Whether the position holds a node or a token.
    fn form(&self, file: &FileColumns, at: Position) -> ElementForm;
    /// Source spelling of the first direct token.
    fn first_token(&self, file: &FileColumns, at: Position) -> Option<RustSpelling>;
    /// String value for semantic reads, preserving the original syntax word.
    fn decoded<'a>(
        &self,
        file: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
        buffer: &'a mut LiteralBuffer,
    ) -> Option<LiteralValue<'a>>;
    /// Property attached by the parser.
    fn property<'a>(&self, file: &'a FileColumns, at: Position, id: PropertyId)
    -> PropertyText<'a>;
}
