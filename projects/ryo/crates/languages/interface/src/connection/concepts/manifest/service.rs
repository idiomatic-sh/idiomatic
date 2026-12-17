//! Crate-internal constructors and accessors for `Support`.
use super::types::ManifestInput;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;

use super::interface::ManifestServicePort;
use super::types::ManifestReader;
use super::types::{ManifestEmission, ManifestSink, Support, SupportAnswer};
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::types::Coverage;
use core::marker::PhantomData;
use instrumentation::{Instruments, PointName};
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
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

impl<'a, R, Out> Extend<ManifestEmission<'a, R>> for ManifestSink<'_, R, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ManifestEmission<'a, R>>,
    {
        for emission in iter {
            match emission {
                ManifestEmission::Write(row) => self.out.write(row),
                ManifestEmission::Partial(report, missing) => self.out.partial(report, missing),
                ManifestEmission::PartialAt(file, report, missing) => {
                    self.out.partial_at(file, report, missing);
                }
            }
        }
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
pub(super) struct ManifestService<I, T> {
    /// Recorder selected by the caller.
    instruments: I,
    /// Policy shared by registered readers and explicit manifest routes.
    table: T,
}

impl<I: Instruments, T> ManifestService<I, T> {
    /// Retain the recorder for all calls.
    pub(super) fn new(instruments: I, table: T) -> Self {
        Self { instruments, table }
    }
}

impl<I: Instruments, T: SymbolTableServicePort + Send + Sync> ManifestServicePort
    for ManifestService<I, T>
{
    type Kit = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn intern(&self, symbols: &mut Symbols, name: NameText<'_>) -> Symbol {
        self.table
            .intern_derived(symbols, ByteSlice::from(&[][..]), name)
    }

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

impl<T> From<AbsenceCause> for Support<T> {
    fn from(cause: AbsenceCause) -> Self {
        Self::absent(cause)
    }
}

impl<Item, Worker> From<PhantomData<(Item, Worker)>>
    for Support<ManifestReader<Item::Relation, Item::Derived, Worker>>
where
    Item: ManifestItem<Worker>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: Rows<<Item::Relation as RelationsItem>::Row>,
{
    fn from(_: PhantomData<(Item, Worker)>) -> Self {
        Self::reads(Item::READER)
    }
}

impl<D> Copy for ManifestInput<'_, D> {}

impl<D> Clone for ManifestInput<'_, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D> Debug for ManifestInput<'_, D> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ManifestInput))
            .field(stringify!(request), &self.request)
            .finish_non_exhaustive()
    }
}

impl<R, D, I, Out> Clone for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<R, D, I, Out> Copy for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
}

impl<R, D, I, Out> Debug for ManifestReader<R, D, I, Out>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ManifestReader))
            .finish_non_exhaustive()
    }
}
