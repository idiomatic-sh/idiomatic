//! Matching requested project relations.
/// Whether a project request's `wanted` relations intersect this language's supported relations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WantedMatch {
    /// At least one wanted relation is answered by this language.
    Matched,
    /// No wanted relation is answered by this language.
    Unmatched,
}
