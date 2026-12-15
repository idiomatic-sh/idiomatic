//! The catalog contract.

use crate::catalog::types::{
    CatalogMembership, Class, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef,
    NodeExtent, Relation, RelationLookup, RelationNotes, RowScope, TreeColumn, TreeCoverage,
    TreeReading,
};
use crate::description::types::HostKind;

/// What a query and a plan read of each relation: names, columns, kinds, form, scope and keys. Every call is total
/// and answers from compile-time data on the unit service `CatalogService`; read once per relation per load or binding.
pub trait Catalog {
    /// Every relation of the catalog, in declaration order.
    fn all(&self) -> &'static [Relation];
    /// The relation's name as rule text writes it.
    fn name(&self, relation: Relation) -> NameRef<'static>;
    /// The relation `text` names, or `NotARelation` when no relation has that name.
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;
    /// The relation a column belongs to.
    fn relation_of(&self, column: Column) -> Relation;
    /// The relation's number, its index in `all()`.
    fn number_of(&self, relation: Relation) -> ryo_table::table::types::Count;
    /// The relation's columns in row order; a static slice, so no allocation per call.
    fn columns(&self, relation: Relation) -> &'static [Column];
    /// The column's name as rule text writes it.
    fn column_name(&self, column: Column) -> NameRef<'static>;
    /// The column of `r` that `text` names, or `NotAColumn`.
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup;
    /// The cell kind a column holds.
    fn kind(&self, column: Column) -> ryo_table::table::types::CellKind;
    /// The cell kinds of the relation's columns, in row order.
    fn kinds(&self, relation: Relation) -> &'static [ryo_table::table::types::CellKind];
    /// How the relation's rows come about: read from the tree with its extent, or filled with its key and size.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{FactForm, NodeExtent, Relation},
    /// };
    ///
    /// assert_eq!(CatalogService.fact_form(Relation::SyntaxChild), FactForm::NodeTable(NodeExtent::Own));
    /// ```
    ///
    /// ```
    /// use ryo_relations::{
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{FactForm, NodeExtent, Relation},
    /// };
    ///
    /// assert_eq!(CatalogService.fact_form(Relation::SyntaxTree), FactForm::NodeTable(NodeExtent::Own));
    /// assert_eq!(CatalogService.fact_form(Relation::SemanticSyntax), FactForm::NodeTable(NodeExtent::Embedded));
    /// ```
    ///
    /// ```
    /// use ryo_relations::{
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{FactForm, Relation, RelationSize},
    /// };
    ///
    /// assert!(matches!(CatalogService.fact_form(Relation::LanguageTarget), FactForm::Filled { size: RelationSize::PerFile, .. }));
    /// assert!(matches!(CatalogService.fact_form(Relation::TokenLink), FactForm::Filled { size: RelationSize::PerElement, .. }));
    /// ```
    fn fact_form(&self, relation: Relation) -> FactForm;
    /// Whether the relation's rows are per file or need the whole project.
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{Relation, RowScope},
    /// };
    ///
    /// assert_eq!(CatalogService.scope_of(Relation::Function), RowScope::File);
    /// assert_eq!(CatalogService.scope_of(Relation::PackageDependency), RowScope::Project);
    /// ```
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// The columns a fill by key is promised on (the item's `KEYS`).
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{CatalogService, catalog::interface::Catalog, catalog::types::Relation};
    ///
    /// let keys = CatalogService.key_columns(Relation::TokenLink);
    /// let names = keys.iter().map(|&c| CatalogService.column_name(c)).collect::<Vec<_>>();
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
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{Expansions, NodeExtent},
    /// };
    ///
    /// assert_eq!(CatalogService.effective_extent(NodeExtent::Embedded, Expansions::Excluded), NodeExtent::Own);
    /// ```
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent;
    /// Whether the relation's rows cover the file's own tree (effective extent `Own`).
    ///
    /// # Examples
    ///
    /// ```
    /// use ryo_relations::{
    ///     CatalogService,
    ///     catalog::interface::Catalog,
    ///     catalog::types::{Expansions, Relation, TreeCoverage},
    /// };
    ///
    /// assert_eq!(CatalogService.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Included), TreeCoverage::NotOwnTree);
    /// ```
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage;
    /// Static native eligibility for the plan. The file binding selects the provider.
    fn tree_reading(&self, relation: Relation) -> TreeReading;
    /// The table cell kind a host-declared column of kind `k` is stored as.
    fn host_cell_kind(&self, kind: HostKind) -> ryo_table::table::types::CellKind;
}

/// Catalog services used when binding declared and hosted schemas.
pub trait ResolveCatalog {
    /// Resolve a name to its relation, scope and tree reading.
    fn resolve(&self, name: NameRef<'_>) -> super::types::SourceLookup;
    /// Declared columns in schema order.
    fn declared_fields(&self, relation: Relation) -> &'static [Column];
    /// Resolve a column's spelling and storage kind.
    fn field(&self, column: Column) -> super::types::CatalogField;
    /// Map the public representation of a hosted cell to its storage kind.
    fn host_kind(&self, kind: HostKind) -> ryo_table::table::types::CellKind;
}

/// One relation's declaration, sealed to this crate's items. Languages write rows through
/// a generic item so the compiler can specialize each writer.
pub trait RelationsItem: Sized + 'static
where
    CatalogMembership: From<[Self; 0]>,
{
    /// The relation's row struct, one pub field per column.
    type Row;
    /// The relation's column enum, one unit variant per column.
    type Column: Copy;
    /// A row's cells as table words (`[CellWord; N]` on the stack).
    type Words: AsRef<[ryo_table::table::types::CellWord]>;
    /// The relation's class.
    const CLASS: Class;
    /// Per file or per project.
    const SCOPE: RowScope;
    /// Whether filling needs the reader's notes.
    const NOTES: RelationNotes;
    /// How rows come about; carries the extent or the size.
    const FORM: FactForm;
    /// The same column order as the typed item, tagged with the relation.
    const COLUMNS: &'static [Column];
    /// The columns a fill by key is promised on (not uniqueness).
    const KEYS: &'static [Column];
    /// Which columns map to which tree node column, for node tables.
    const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    /// A row's cells as words; called once per row a language writes.
    fn words(row: Self::Row) -> Self::Words;
    /// The relation this item declares.
    fn relation() -> Relation;
    /// The item's columns in row order, a static slice.
    fn columns() -> &'static [Self::Column];
    /// The cell kinds in row order.
    fn kinds() -> &'static [ryo_table::table::types::CellKind];
    /// The cell kind of one column.
    fn kind(column: Self::Column) -> ryo_table::table::types::CellKind;
}

/// Position of a typed column in the declaration stored by the catalog.
pub(crate) trait ColumnOrdinal {
    /// Erase the typed identity to its zero-based position.
    fn ordinal(self) -> ryo_table::table::schema::ColumnNumber;
}

/// Select the readers used to bind declared schemas and closed vocabulary.
pub trait CatalogServicePort: Catalog + ResolveCatalog {
    /// Describe the schema of a resolved source.
    fn description(
        &self,
    ) -> impl crate::description::interface::DescriptionServicePort + Send + Sync + use<Self>;
    /// Project closed vocabulary blocks for typed columns.
    fn terms(&self) -> impl crate::terms::interface::TermsServicePort + Send + Sync + use<Self>;
}
