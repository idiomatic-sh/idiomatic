//! UTF-8 fragments and match coordinates used when splitting paths.
use std::ops::Range;

/// The unconsumed suffix of an authored capture pattern.
#[derive(Clone, Copy)]
pub(crate) struct PatternFragment<'a>(pub &'a str);
/// A validated UTF-8 portion of the file or dictionary path.
#[derive(Clone, Copy, Default)]
pub(crate) struct PathFragment<'a>(pub &'a str);
/// A match interval at character boundaries in the complete input spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotRange(pub Range<usize>);
