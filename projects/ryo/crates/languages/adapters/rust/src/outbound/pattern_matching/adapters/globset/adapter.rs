//! The matching port, implemented with `globset`: a `*` stays within a segment.

use super::types::Matcher;
use crate::domain::paths::types::EntryName;
use crate::domain::paths::types::Matching;
use crate::domain::rust_targets::types::Pattern;
use crate::outbound::pattern_matching::errors::PatternMatchingError;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;

/// The `globset` matching adapter.
#[derive(Debug)]
pub(crate) struct PatternMatchingGlobsetAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
}

impl<I: ryo_language::Instruments> PatternMatchingOutboundPort
    for PatternMatchingGlobsetAdapter<I>
{
    fn matches(
        &self,
        pattern: &Pattern,
        text: &EntryName,
    ) -> Result<Matching, PatternMatchingError> {
        Matcher::try_from(&*pattern.0).map(|matcher| {
            if matcher.compiled.is_match(&*text.0) {
                Matching::Matches
            } else {
                Matching::Differs
            }
        })
    }

    fn match_batch(
        &self,
        pattern: &Pattern,
        names: &[&EntryName],
    ) -> Result<Vec<Matching>, PatternMatchingError> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PatternMatchingGlobsetAdapter.match_batch)
            )),
            || {
                let matcher = Matcher::try_from(&*pattern.0)?;
                Ok(names
                    .iter()
                    .map(|name| {
                        if matcher.compiled.is_match(&*name.0) {
                            Matching::Matches
                        } else {
                            Matching::Differs
                        }
                    })
                    .collect())
            },
        )
    }
}
