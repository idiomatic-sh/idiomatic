//! CSS tokens classified during parsing and projection.
use super::types::{MirrorToken, Token, UrlRowCandidate};
use ryo_language::ReferenceRow;

/// Rules of the CSS tokens vocabulary.
pub(crate) trait TokensServicePort: Send + Sync + 'static {
    /// The mirror of an opening token (§5.3): the `)-token` of a `(-token` or a `function-token`, the `]-token` of a `[-token`, the
    /// `}-token` of a `{-token`; nothing for any other token.
    fn mirror(&self, token: Token) -> MirrorToken;

    /// Stream decoded rows, closing each pull before lending its result.
    /// Charge exhaustion once, even if the caller polls the stream again.
    fn emit_url_rows(
        &self,
        candidates: impl Iterator<Item = UrlRowCandidate>,
    ) -> impl Iterator<Item = ReferenceRow>;
}
