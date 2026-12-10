//! Eligibility and keyed access derived from a declared relation.

use crate::catalog::types::{
    Column, ColumnKeyness, Expansions, FactForm, NodeExtent, Relation, RowScope, TreeCoverage,
    TreeReading,
};

/// Interpret indexing and tree coverage from the fixed schema.
pub(crate) trait Form {
    /// How this relation supplies its rows.
    fn fact_form(&self, relation: Relation) -> FactForm;
    /// The file or project scope for the relation.
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// Declared columns used for keyed filling.
    fn key_columns(&self, relation: Relation) -> &'static [Column];
    /// Whether the column itself uniquely identifies a row.
    fn is_key(&self, column: Column) -> ColumnKeyness;
    /// The source extent visible under the selected expansion mode.
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent;
    /// Whether the effective extent covers the own tree.
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage;
    /// How to read the given relation from a file.
    fn tree_reading(&self, relation: Relation) -> TreeReading;
}
