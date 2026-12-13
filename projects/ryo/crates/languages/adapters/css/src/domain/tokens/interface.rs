//! Reading decoded CSS URL tokens.

use ryo_language::{NameText, Position};

/// Read URL occurrences from bare tokens and functions in a stylesheet.
pub(crate) trait Tokens {
    /// The provider's selected reader for syntax data.
    type View;

    /// Visit bare URLs followed by decoded URL functions.
    fn emit_url_rows<'a, S>(&self, syntax: &S, emit: impl FnMut(Position, NameText<'a>))
    where
        Self::View: TokenReads<'a, S>;
}

/// Syntax operations required to read bare and functional URLs.
pub(crate) trait TokenReads<'a, S> {
    /// Bare URLs in source order.
    fn url_positions(&self, syntax: &S) -> &'a [Position];
    /// Function nodes in source order.
    fn function_positions(&self, syntax: &S) -> &'a [Position];
    /// The opening function token, if present.
    fn function_token(&self, syntax: &S, at: Position) -> Option<Position>;
    /// Recorded URL text of a bare URL or function token.
    fn decoded_url(&self, syntax: &S, at: Position) -> Option<NameText<'a>>;
}
