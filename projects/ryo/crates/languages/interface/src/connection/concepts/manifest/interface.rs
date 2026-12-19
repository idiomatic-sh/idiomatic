//! Stop at the first requested relation supported by the language.
use super::types::{ManifestInput, ManifestSink};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::types::Coverage;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;

/// A registered reader specialized to the caller’s concrete row sink.
pub enum ManifestReader<R, D, I, Out = ProjectFileRows>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    Out: Rows<R::Row>,
{
    /// Emits rows of relation `R` and interns names into `Symbols`.
    Declared {
        /// Emits rows of relation `R` and interns names into `Symbols`.
        read: fn(&I, &ManifestInput<'_, D>, &mut Symbols, ManifestSink<'_, R, Out>),
        /// Phantom marker tying this reader to catalog relation `R`.
        relation: PhantomData<fn() -> R>,
    },
}

/// The project worker shared by manifest selection and all registered readers.
pub trait ManifestServicePort: Send + Sync {
    /// Recorder used to measure the linked project.
    type Kit: Instruments;
    /// Borrow the recorder for provider-specific measurements.
    fn instruments(&self) -> &Self::Kit;
    /// Intern a derived project spelling without borrowing source file bytes.
    fn intern(&self, symbols: &mut Symbols, name: NameText<'_>) -> Symbol;

    /// Stop at the first requested relation supported by the language.
    fn select(&self, requested: impl Iterator<Item = Coverage>) -> WantedMatch;
}
