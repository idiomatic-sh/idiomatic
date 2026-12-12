//! The types of the globset matching adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use tastemaker_values::domain::selectors::types::{PathTest, Spelling};

/// Bounded cache of compiled spellings with FIFO eviction.
#[derive(Default)]
pub(crate) struct CompiledCache {
    /// Compiled tests keyed by spelling.
    pub entries: HashMap<Spelling, Arc<dyn PathTest>>,
    /// Insertion order for FIFO eviction once `COMPILED_PATTERNS` is reached.
    pub order: VecDeque<Spelling>,
}

/// The spellings compiled so far, each with its test, bounded by `COMPILED_PATTERNS`.
#[derive(Default)]
pub(crate) struct CompiledPatterns(pub Mutex<CompiledCache>);
