//! Live file facts.
use super::schema::{NodeLookup, TokenLookup, TreeWork};
use crate::walk::concepts::{
    syntax_stream::schema::{FileFlow, RawComment, SyntaxValue},
    syntax_visit::schema::SiblingSignificance,
};
use crate::{
    ByteSpan, Count, FieldCode, KindBits, NameText, SyntaxProperty, connection::errors::WalkError,
};
/// File bytes.
type Source<'a> = &'a [u8];
/// Borrowed parse and demand-driven facts.
pub trait SyntaxTreeServicePort {
    /// Stable identity in one parse.
    type Node: Copy + Eq;
    /// File production.
    fn root(&self) -> Self::Node;
    /// Observe work without triggering analysis.
    fn analysis_state(&self) -> TreeWork;
    /// Original file bytes.
    fn source(&self) -> Source<'_>;
    /// Name selecting the dialect.
    fn file(&self) -> NameText<'_>;
    /// Grammar kind.
    fn kind(&self, node: Self::Node) -> KindBits;
    /// Operator kind or zero.
    fn tag(&self, node: Self::Node) -> KindBits;
    /// File extent.
    fn span(&self, node: Self::Node) -> ByteSpan;
    /// Incoming role.
    fn field(&self, node: Self::Node) -> FieldCode;
    /// Zero based child index.
    fn ordinal(&self, node: Self::Node) -> Count;
    /// Preceding significant children.
    fn significant(&self, node: Self::Node) -> Count;
    /// Contribution to sibling positions.
    fn significance(&self, node: Self::Node) -> SiblingSignificance;
    /// Parent production.
    fn parent(&self, node: Self::Node) -> NodeLookup<Self::Node>;
    /// First production.
    fn first_child(&self, node: Self::Node) -> NodeLookup<Self::Node>;
    /// Following production.
    fn next_sibling(&self, node: Self::Node) -> NodeLookup<Self::Node>;
    /// Preceding production.
    fn prev_sibling(&self, node: Self::Node) -> NodeLookup<Self::Node>;
    /// Direct production count.
    fn child_count(&self, node: Self::Node) -> Count;
    /// Direct production.
    fn child(&self, node: Self::Node, index: Count) -> NodeLookup<Self::Node>;
    /// Occurrences of a role.
    fn field_child_count(&self, node: Self::Node, field: FieldCode) -> Count;
    /// Occurrence of a role.
    fn field_child(
        &self,
        node: Self::Node,
        field: FieldCode,
        index: Count,
    ) -> NodeLookup<Self::Node>;
    /// Fully enclosed lexemes.
    fn token_count(&self, node: Self::Node) -> Count;
    /// Capture local lexeme.
    fn token(&self, node: Self::Node, index: Count) -> TokenLookup;
    /// Query the live capture.
    /// # Errors
    /// Reports unsupported properties and failed analyses.
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError>;
    /// Source comments.
    fn comments(&self) -> &[RawComment];
    /// Control flow.
    /// # Errors
    /// Fails if the grammar cannot provide flow.
    fn flow_graph(&self) -> Result<&FileFlow, WalkError>;
    /// Diagnosed spans.
    fn diagnostics(&self) -> &[ByteSpan];
}
