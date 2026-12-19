//! The description contract.
use super::types::ColumnDescription;
use crate::catalog::types::{
    CatalogField, Class, Column, Folder, Provenance, Relation, RelationNotes, RelationPromise,
};
use crate::terms::types::Vocabulary;

/// What is said of a relation beyond its shape: class, folder, provenance, promise, notes and vocabularies. Read by
/// screen (`class_of`), project (`needs_notes`), the language and programs (the promise), per request or at link.
pub trait DescriptionServicePort {
    /// The relation's class (code, document, manifest, ..), which screen groups by.
    fn class_of(&self, relation: Relation) -> Class;
    /// The folder the relation's item lives in.
    fn folder_of(&self, relation: Relation) -> Folder;
    /// Where the relation's rows come from: the engine, manifests or trees.
    fn provenance_of(&self, relation: Relation) -> Provenance;
    /// Whether every language must fill the relation (`Baseline`) or only one that claims its capability.
    fn promise_of(&self, relation: Relation) -> RelationPromise;
    /// Whether filling the relation needs the reader's notes.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort as _,
    ///     catalog::types::{Relation, RelationNotes},
    ///     description::interface::DescriptionServicePort as _,
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
    /// let description = composition::catalog(instrumentation::Off).description();
    /// assert_eq!(description.needs_notes(Relation::SourceDependency), RelationNotes::Needed);
    /// assert_eq!(description.needs_notes(Relation::Function), RelationNotes::Unneeded);
    /// ```
    fn needs_notes(&self, relation: Relation) -> RelationNotes;
    /// Whether the column's symbols are open names or words of a closed block.
    fn vocabulary_of(&self, column: Column) -> Vocabulary;
    /// Keep declaration order and resolve the vocabulary of every field.
    fn describe(
        &self,
        fields: impl ExactSizeIterator<Item = CatalogField>,
    ) -> Vec<ColumnDescription>
    where
        Self: Sized;
}
