//! Read-only lexical view of a rejected source file when the provider still exposes lexical facts.

use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::schema::{
    SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
};
use crate::{Flag, KindBits, Offset, SyntaxProperty};

/// Read-only lexical view of a rejected source file when the provider still exposes lexical facts.
pub trait LexicalFileServicePort {
    /// Append all lexical tokens and trivia in the file matching `selection` into `out`.
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList);

    /// Resolve a lexical fact for a token lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn token_fact(
        &self,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError>;

    /// File-level present and consecutive-significant adjacent lexical token kind masks when supported.
    fn token_kind_masks(&self) -> TokenKindMasks;

    /// Whether the file may contain at least one lexical token of `kind`.
    ///
    /// Returns `Flag::Lowered` only when `kind` is guaranteed absent from this file.
    fn has_token_kind(&self, kind: KindBits) -> Flag;

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Logical-line end offset for a construct starting at `offset`.
    fn logical_line_end(&self, offset: Offset) -> Offset;
}
