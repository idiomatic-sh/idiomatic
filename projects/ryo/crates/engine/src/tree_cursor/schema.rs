//! Traversal facts.
use ryo_language::TokenDemand;
/// Zero-based position among delivered nodes in this file.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct PreorderId(pub u64);
/// Control descent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WalkAction {
    /// Visit children.
    Descend,
    /// Omit all descendants.
    SkipSubtree,
}
/// Decide admission and lexical demand before the provider opens a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileSelection {
    /// Do not parse the file.
    Skip,
    /// Parse once with the requested lexical coverage.
    Parse(TokenDemand),
}
