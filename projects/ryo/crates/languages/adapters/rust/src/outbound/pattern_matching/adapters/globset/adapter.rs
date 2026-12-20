//! The matching port, implemented with `globset`: a `*` stays within a segment.
use super::types::Matcher;
use crate::domain::paths::types::{EntryName, Matching};
use crate::domain::rust_targets::types::Pattern;
use crate::outbound::pattern_matching::errors::PatternMatchingError;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::pattern_matching::types::PatternMatches;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The `globset` matching adapter.
#[derive(Debug)]
pub(super) struct PatternMatchingGlobsetAdapter<I> {
    /// Kit chosen by the provider composition root.
    kit: I,
}

impl<I: Instruments> PatternMatchingGlobsetAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> PatternMatchingOutboundPort for PatternMatchingGlobsetAdapter<I> {
    fn matches(
        &self,
        pattern: &Pattern,
        text: &EntryName,
    ) -> Result<Matching, PatternMatchingError> {
        self.kit.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PatternMatchingGlobsetAdapter.matches)
            )),
            || {
                Matcher::try_from(&*pattern.0).map(|matcher| {
                    if matcher.compiled.is_match(&*text.0) {
                        Matching::Matches
                    } else {
                        Matching::Differs
                    }
                })
            },
        )
    }

    fn match_batch(
        &self,
        pattern: &Pattern,
        names: &[&EntryName],
    ) -> Result<PatternMatches, PatternMatchingError> {
        self.kit.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PatternMatchingGlobsetAdapter.match_batch)
            )),
            || {
                let matcher = Matcher::try_from(&*pattern.0)?;
                Ok(PatternMatches(
                    names
                        .iter()
                        .map(|name| {
                            if matcher.compiled.is_match(&*name.0) {
                                Matching::Matches
                            } else {
                                Matching::Differs
                            }
                        })
                        .collect(),
                ))
            },
        )
    }
}
