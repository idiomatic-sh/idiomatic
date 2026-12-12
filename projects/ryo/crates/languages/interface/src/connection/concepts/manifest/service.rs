//! Crate-internal constructors and accessors for `Support`.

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
    pub(crate) const fn absent(cause: AbsenceCause) -> Self {
        Self(SupportAnswer::NotInThisLanguage(cause))
    }

    /// Borrows the internal verdict inside the crate.
    #[inline]
    pub(crate) const fn as_answer(&self) -> &SupportAnswer<T> {
        &self.0
    }
}

/// Decide whether a project needs to resolve any requested manifest relations.
pub(crate) struct ManifestDemand<'i, I: Instruments> {
    /// The worker already bound to the linked project.
    instruments: &'i I,
}

impl<'i, I: Instruments> ManifestDemand<'i, I> {
    /// Bind the selector to this project's instruments.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Stop at the first relation answered by this project.
    pub(crate) fn select(&self, mut requested: impl Iterator<Item = Coverage>) -> WantedMatch {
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
