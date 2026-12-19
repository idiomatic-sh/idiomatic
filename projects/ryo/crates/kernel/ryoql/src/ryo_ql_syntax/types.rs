//! Values crossing the syntax boundary.
use crate::query_tokens::types::QueryView;

/// What a parameter holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParameterType {
    /// A yes or no.
    Flag,
    /// A whole number.
    Number,
    /// Text: a string, a path or a glob.
    Text,
    /// A list or a set of numbers.
    Numbers,
    /// A list or a set of text.
    Texts,
    /// A list of sets of text: the sets in order.
    TextSets,
    /// A list of tables of text, each a row: `list<table>`.
    Tables,
}

/// Unchecked name and text of one input document.
#[derive(Debug)]
pub struct QueryModuleText<'a> {
    /// Logical identifier.
    pub id: QueryView<'a>,
    /// Original document bytes.
    pub text: QueryView<'a>,
}
