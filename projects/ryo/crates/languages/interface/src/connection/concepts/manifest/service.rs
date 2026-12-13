//! Manifest support verdicts and request demand selection.

use super::types::{Support, SupportAnswer, WantedMatch};
use crate::connection::concepts::manifest_demand::interface::ManifestDemand;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::types::Coverage;
use instrumentation::{Instruments, PointName};
use ryo_relations::AbsenceCause;

impl<T> Support<T> {
    /// Constructs a supported verdict inside the crate.
    #[inline]
    pub(crate) const fn reads(value: T) -> Self {
        Self(SupportAnswer::Reads(value))
    }

    /// Constructs an absent verdict for an unsupported relation.
    #[inline]
    #[must_use = "return the absence verdict to the manifest dispatcher"]
    pub const fn absent(cause: AbsenceCause) -> Self {
        Self(SupportAnswer::NotInThisLanguage(cause))
    }
}

impl<T> AsRef<SupportAnswer<T>> for Support<T> {
    #[inline]
    fn as_ref(&self) -> &SupportAnswer<T> {
        &self.0
    }
}

/// Decide whether a project needs to resolve any requested manifest relations.
#[derive(Clone, Debug)]
pub struct ManifestDemandService<I> {
    /// The worker already bound to the linked project.
    instruments: I,
}

impl<I: Instruments> ManifestDemandService<I> {
    /// Bind the selector to this project's instruments.
    #[must_use = "bind demand selection to a linked project"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ManifestDemand for ManifestDemandService<I> {
    fn select(&self, mut requested: impl Iterator<Item = Coverage>) -> WantedMatch {
        // Pulling the iterator invokes the provider's coverage checks.
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ManifestDemand));
        let answer = if requested.any(|coverage| coverage == Coverage::Answers) {
            WantedMatch::Matched
        } else {
            WantedMatch::Unmatched
        };
        self.instruments.leave(start, &[]);
        answer
    }
}
