//! Crate-internal constructors and accessors for `Support`.

use super::interface::ManifestDemand;
use super::types::{Support, SupportAnswer, WantedMatch};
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

    /// Constructs an absent verdict inside the crate.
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
        self.instruments
            .measure_leaf(PointName::from(LanguagePoint::ManifestDemand), || {
                if requested.any(|coverage| coverage == Coverage::Answers) {
                    WantedMatch::Matched
                } else {
                    WantedMatch::Unmatched
                }
            })
    }
}
