//! Crate-internal constructors and accessors for `Support`.
use super::types::{ManifestSink, Support, SupportAnswer, WantedMatch};
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::types::Coverage;
use core::marker::PhantomData;
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::terms::types::AbsenceCause;

impl<'a, R, Out> From<&'a mut Out> for ManifestSink<'a, R, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    #[inline]
    fn from(out: &'a mut Out) -> Self {
        Self {
            out,
            relation: PhantomData,
        }
    }
}

impl<R, Out> Rows<R::Row> for ManifestSink<'_, R, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    #[inline]
    fn write(&mut self, row: R::Row) {
        self.out.write(row);
    }

    #[inline]
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.out.partial(report, missing);
    }

    #[inline]
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.out.partial_at(file, report, missing);
    }
}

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
