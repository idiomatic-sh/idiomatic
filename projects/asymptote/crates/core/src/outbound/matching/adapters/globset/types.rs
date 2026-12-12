//! Cached compiled glob sets retained by the globset adapter.

use std::collections::HashMap;
use std::sync::Mutex;

use asymptote_values::domain::selection::types::PathPattern;
use globset::GlobSet;

/// Bounded cache of compiled [`GlobSet`] matchers, keyed by the ordered pattern slice and capped at
/// [`super::constants::COMPILED_SETS`].
#[derive(Debug, Default)]
pub(super) struct CompiledSets(pub Mutex<HashMap<Vec<PathPattern>, GlobSet>>);
