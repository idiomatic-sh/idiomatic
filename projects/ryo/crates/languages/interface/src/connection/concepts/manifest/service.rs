//! Crate-internal constructors and accessors for `Support`.
use super::interface::ManifestServicePort;
use super::types::{ManifestSink, Support, SupportAnswer};
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::types::Coverage;
use core::marker::PhantomData;
use instrumentation::{Instruments, PointName};
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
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
}
impl<'a, T> From<&'a Support<T>> for &'a SupportAnswer<T> {
    fn from(value: &'a Support<T>) -> Self {
        &value.0
    }
}

/// Decide whether a project needs to resolve any requested manifest relations.
pub(super) struct ManifestService<I> {
    /// Recorder selected by the caller.
    instruments: I,
}

impl<I: Instruments> ManifestService<I> {
    /// Retain the recorder for all calls.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ManifestServicePort for ManifestService<I> {
    /// Stop at the first relation answered by this project.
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
