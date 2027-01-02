//! Static vocabulary constants and empty vocabulary template.

use super::types::{FieldNames, WalkKinds, WalkVocabulary};
use crate::Count;
use crate::author::types::FixedNames;

/// Empty static string constant.
pub const EMPTY_STR: &str = "";

/// Empty static `WalkVocabulary` constant for tests and minimal fixtures.
pub const EMPTY_WALK_VOCABULARY: WalkVocabulary = WalkVocabulary {
    grammar: Vec::new(),
    roots: Vec::new(),
    node_kinds: Count::ZERO,
    kinds: WalkKinds(Vec::new()),
    fields: FieldNames(Vec::new()),
    fixed: FixedNames(Vec::new()),
};
