//! The matching port, implemented with globset: `*` stops at a `/`, as git's and Tastemaker's globs do.

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

use super::constants::{COMPILED_SETS, JOIN};
use super::types::CompiledSets;
use crate::outbound::matching::errors::MatchingError;
use crate::outbound::matching::interface::MatchingPort;
use asymptote_values::domain::selection::types::{PathMatch, PathPattern};
use asymptote_values::domain::violations::types::RepoPath;

/// The globset matching adapter, retaining a bounded cache of compiled [`GlobSet`] matchers.
#[derive(Debug, Default)]
pub(crate) struct MatchingGlobsetAdapter {
    /// Compiled pattern sets cached across calls, bounded by [`COMPILED_SETS`].
    compiled: CompiledSets,
}

#[cfg(test)]
impl MatchingGlobsetAdapter {
    /// Exposes the compiled set cache to colocated adapter tests.
    pub(super) const fn compiled(&self) -> &CompiledSets {
        &self.compiled
    }
}

/// Compiles `patterns` into a [`GlobSet`] where `*` does not cross `/`.
fn compile(patterns: &[PathPattern]) -> Result<GlobSet, MatchingError> {
    let globs = patterns
        .iter()
        .map(|pattern| {
            GlobBuilder::new(&pattern.0)
                .literal_separator(true)
                .build()
                .map_err(|error| MatchingError::Pattern {
                    pattern: pattern.0.to_string(),
                    reason: error.kind().to_string(),
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut builder = GlobSetBuilder::new();
    globs
        .into_iter()
        .fold(&mut builder, |builder, glob| builder.add(glob))
        .build()
        .map_err(|error| MatchingError::Pattern {
            pattern: patterns
                .iter()
                .map(|pattern| &*pattern.0)
                .collect::<Vec<_>>()
                .join(JOIN),
            reason: error.to_string(),
        })
}

/// Evaluates a compiled `set` against `path`.
fn evaluate(set: &GlobSet, path: &RepoPath) -> PathMatch {
    if set.is_match(&*path.0) {
        PathMatch::Matched
    } else {
        PathMatch::Unmatched
    }
}

impl MatchingPort for MatchingGlobsetAdapter {
    fn matches(
        &self,
        patterns: &[PathPattern],
        path: &RepoPath,
    ) -> Result<PathMatch, MatchingError> {
        if patterns.is_empty() {
            return Ok(PathMatch::Matched);
        }
        {
            let sets = self
                .compiled
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(set) = sets.get(patterns) {
                return Ok(evaluate(set, path));
            }
        }
        let set = compile(patterns)?;
        let result = evaluate(&set, path);
        let mut sets = self
            .compiled
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !sets.contains_key(patterns) {
            if sets.len() >= COMPILED_SETS {
                sets.clear();
            }
            drop(sets.insert(patterns.to_vec(), set));
        }
        Ok(result)
    }
}
