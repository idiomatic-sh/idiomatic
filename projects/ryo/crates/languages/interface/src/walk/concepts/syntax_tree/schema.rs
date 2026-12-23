//! Read-only grammar facts.
use crate::walk::concepts::{
    syntax_stream::schema::FileAnalysis, syntax_visit::schema::SiblingSignificance,
};
use crate::{ByteSpan, KindBits};
/// Actual parser work.
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct TreeWork {
    /// Deepest completed analysis.
    pub analysis: FileAnalysis,
    /// Lexemes indexed.
    pub tokens_scanned: u64,
    /// Property requests.
    pub facts_queried: u64,
}
/// Navigation result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeLookup<N> {
    /// Related production.
    Found(N),
    /// No relation.
    Missing,
}
/// Lexeme in source coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxToken {
    /// Vocabulary index.
    pub kind: KindBits,
    /// File range.
    pub span: ByteSpan,
    /// Contribution to sibling positions.
    pub significance: SiblingSignificance,
}
/// Lexeme by local index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenLookup {
    /// Fully contained lexeme.
    Found(SyntaxToken),
    /// Outside this production.
    Missing,
}
