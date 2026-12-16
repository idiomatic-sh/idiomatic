//! UTF-8 fragments and match coordinates used when splitting paths.
use std::ops::Range;

/// The unconsumed suffix of an authored capture pattern.
#[derive(Debug, Clone, Copy)]
pub struct PatternFragment<'a>(pub &'a str);
/// A validated UTF-8 portion of the file or dictionary path.
#[derive(Debug, Clone, Copy, Default)]
pub struct PathFragment<'a>(pub &'a str);
/// A match interval at character boundaries in the complete input spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotRange(pub Range<usize>);
