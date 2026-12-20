//! A deterministic stand-in for the shared adapter contract.
use super::super::errors::PatternMatchingError;
use super::super::interface::PatternMatchingOutboundPort;
use super::super::types::PatternMatches;
use crate::domain::paths::types::{EntryName, Matching};
use crate::domain::rust_targets::types::Pattern;
use crate::domain::workspaces::types::Reason;

/// Match literal paths and trailing single-segment stars.
pub(crate) struct PatternMatchingFake;
impl PatternMatchingOutboundPort for PatternMatchingFake {
    fn matches(
        &self,
        pattern: &Pattern,
        text: &EntryName,
    ) -> Result<Matching, PatternMatchingError> {
        validate(pattern)?;
        let matched = pattern.0.strip_suffix('*').map_or_else(
            || text.0 == pattern.0,
            |prefix| {
                text.0
                    .strip_prefix(prefix)
                    .is_some_and(|tail| !tail.contains('/'))
            },
        );
        Ok(if matched {
            Matching::Matches
        } else {
            Matching::Differs
        })
    }
    fn match_batch(
        &self,
        pattern: &Pattern,
        names: &[&EntryName],
    ) -> Result<PatternMatches, PatternMatchingError> {
        validate(pattern)?;
        names
            .iter()
            .map(|name| self.matches(pattern, name))
            .collect::<Result<Vec<_>, _>>()
            .map(PatternMatches)
    }
}

/// Reject malformed classes even if the directory was empty.
fn validate(pattern: &Pattern) -> Result<(), PatternMatchingError> {
    if pattern.0.contains('[') {
        return Err(PatternMatchingError::Invalid {
            pattern: pattern.clone(),
            reason: Reason("unsupported class".into()),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
