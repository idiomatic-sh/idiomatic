//! The catalog contract.
use super::types::{CatalogField, SourceLookup};
use crate::catalog::types::{
    Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent, Relation,
    RelationLookup, RowScope, TreeCoverage, TreeReading,
};
use crate::cells::interface::CellsServicePort;
use crate::description::interface::DescriptionServicePort;
use crate::description::types::HostKind;
use crate::form::interface::FormServicePort;
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::interface::TermsServicePort;
use ryo_table::table::types::{CellKind, Count};

/// Read declared schemas and select the worker's vocabulary and description services.
pub trait CatalogServicePort {
    /// Select the typed row encoder with this worker's recorder.
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<Self>;
    /// Select the file-scoped and project-scoped report writer.
    fn row_writer(&self) -> impl RowWriterServicePort + Clone + Send + Sync + use<Self>;
    /// Select the streaming projection bound to both row services.
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<Self>;
    /// Every relation of the catalog, in declaration order.
    fn all(&self) -> &'static [Relation];
    /// The relation's name as rule text writes it.
    fn name(&self, relation: Relation) -> NameRef<'static>;
    /// The relation `text` names, or `NotARelation` when no relation has that name.
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;
    /// The relation a column belongs to.
    fn relation_of(&self, column: Column) -> Relation;
    /// The relation's number, its index in `all()`.
    fn number_of(&self, relation: Relation) -> Count;
    /// The relation's columns in row order; a static slice, so no allocation per call.
    fn columns(&self, relation: Relation) -> &'static [Column];
    /// The column's name as rule text writes it.
    fn column_name(&self, column: Column) -> NameRef<'static>;
    /// The column of `r` that `text` names, or `NotAColumn`.
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup;
    /// The cell kind a column holds.
    fn kind(&self, column: Column) -> CellKind;
    /// The cell kinds of the relation's columns, in row order.
    fn kinds(&self, relation: Relation) -> &'static [CellKind];
    /// How the relation's rows come about: read from the tree with its extent, or filled with its key and size.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{FactForm, NodeExtent, Relation},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert_eq!(catalog.fact_form(Relation::SyntaxChild), FactForm::NodeTable(NodeExtent::Own));
    /// ```
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{FactForm, NodeExtent, Relation},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert_eq!(catalog.fact_form(Relation::SyntaxTree), FactForm::NodeTable(NodeExtent::Own));
    /// assert_eq!(catalog.fact_form(Relation::SemanticSyntax), FactForm::NodeTable(NodeExtent::Embedded));
    /// ```
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{FactForm, Relation, RelationSize},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert!(matches!(catalog.fact_form(Relation::LanguageTarget), FactForm::Filled { size: RelationSize::PerFile, .. }));
    /// assert!(matches!(catalog.fact_form(Relation::TokenLink), FactForm::Filled { size: RelationSize::PerElement, .. }));
    /// ```
    fn fact_form(&self, relation: Relation) -> FactForm;
    /// Whether the relation's rows are per file or need the whole project.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{Relation, RowScope},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert_eq!(catalog.scope_of(Relation::Function), RowScope::File);
    /// assert_eq!(catalog.scope_of(Relation::PackageDependency), RowScope::Project);
    /// ```
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// The columns a fill by key is promised on (the item's `KEYS`).
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{factory, catalog::interface::CatalogServicePort, catalog::types::Relation};
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// let keys = catalog.key_columns(Relation::TokenLink);
    /// let names = keys.iter().map(|&c| catalog.column_name(c)).collect::<Vec<_>>();
    /// assert_eq!(names, ["source".into(), "target".into()]);
    /// ```
    fn key_columns(&self, relation: Relation) -> &'static [Column];
    /// Whether no two rows share the column; derived from the item's form, never from `KEYS`.
    fn is_key(&self, column: Column) -> ColumnKeyness;
    /// The extent a node table covers once the language's macro expansions are counted or not.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{Expansions, NodeExtent},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert_eq!(catalog.effective_extent(NodeExtent::Embedded, Expansions::Excluded), NodeExtent::Own);
    /// ```
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent;
    /// Whether the relation's rows cover the file's own tree (effective extent `Own`).
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     catalog::interface::CatalogServicePort,
    ///     catalog::types::{Expansions, Relation, TreeCoverage},
    /// };
    ///
    /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
    /// let catalog = composition::catalog(instrumentation::Off);
    /// assert_eq!(catalog.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Included), TreeCoverage::NotOwnTree);
    /// ```
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage;
    /// Static native eligibility for the plan. The file binding selects the provider.
    fn tree_reading(&self, relation: Relation) -> TreeReading;
    /// The table cell kind a host-declared column of kind `k` is stored as.
    fn host_cell_kind(&self, kind: HostKind) -> CellKind;
    /// Resolve a name to its relation, scope and tree reading.
    fn resolve(&self, name: NameRef<'_>) -> SourceLookup;
    /// Declared columns in schema order.
    fn declared_fields(&self, relation: Relation) -> &'static [Column];
    /// Resolve a column's spelling and storage kind.
    fn field(&self, column: Column) -> CatalogField;
    /// Describe the schema of a resolved source.
    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<Self>;
    /// Project closed vocabulary blocks for typed columns.
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<Self>;
}
