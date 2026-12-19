//! Catalog data and conversions.
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::NodeColumn;

/// Borrowed spelling at the catalog source boundary.
pub(super) type NameSpelling<'a> = &'a str;
/// What a relation is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    /// Code: declarations, scopes, references and what they say of one another.
    Code,
    /// Documents of prose: the text a reader reads.
    Document,
    /// What the engine gives for every file.
    Engine,
    /// Keyed documents: mappings, entries and sequences.
    Keyed,
    /// Facts read directly from a complete lexical token stream, independent of AST recovery.
    Lexical,
    /// Literal payloads such as string and numeric values.
    Literal,
    /// What a project's manifests say.
    Manifest,
    /// The shape of the tree itself, which every language has.
    Structure,
}

/// Whether a column says which row a row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColumnKeyness {
    /// No two rows of the relation hold the same value in it.
    Key,
    /// Rows may share a value in it.
    Plain,
}

/// Column lookup in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnLookup {
    /// Found.
    Found(Column),
    /// The relation has no column by that name.
    NotAColumn,
}

/// How the engine reaches a relation's rows: the one fact the catalog states for each relation, so the engine never names one.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{FactForm, NodeExtent, Relation},
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let catalog = composition::catalog(instrumentation::Off);
/// assert_eq!(catalog.fact_form(Relation::SyntaxChild), FactForm::NodeTable(NodeExtent::Own));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactForm {
    /// The language fills the file's rows once, on first use; the key says how the engine indexes them.
    Filled {
        /// The key used to retrieve rows from the filled relation.
        key: FilledKey,
        /// How the number of rows grows with its source.
        size: RelationSize,
    },
    /// Every column is a column of the node table, read in place (`NodeColumn`); the language fills nothing.
    NodeTable(NodeExtent),
}

/// How the engine indexes a filled relation's rows.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{FactForm, FilledKey, Relation, RelationSize},
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let catalog = composition::catalog(instrumentation::Off);
/// assert_eq!(catalog.fact_form(Relation::LanguageTarget),
///     FactForm::Filled { key: FilledKey::Whole, size: RelationSize::PerFile });
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilledKey {
    /// Any number of rows per value of the column.
    Many(Column),
    /// At most one row per value of the column.
    Unique(Column),
    /// No node key: read whole (a key that is not a node is a made table's `Many`).
    Whole,
}

/// Which ids of the node table a relation of the node-table form has rows for: what its catalog item declares as `extent`.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{FactForm, NodeExtent, Relation},
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let catalog = composition::catalog(instrumentation::Off);
/// assert_eq!(catalog.fact_form(Relation::SyntaxTree), FactForm::NodeTable(NodeExtent::Own));
/// assert_eq!(catalog.fact_form(Relation::SemanticSyntax), FactForm::NodeTable(NodeExtent::Embedded));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeExtent {
    /// A separately parsed expression carried by a source element, not a macro expansion.
    Embedded,
    /// The file's own tree: its nodes, then its tokens.
    Own,
}

/// Tree reading in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeReading {
    /// Nodes.
    Nodes,
    /// Edges.
    Edges,
    /// Places.
    Places,
    /// Token links.
    TokenLinks,
    /// The language fills the file's rows once, on first use; the key says how the engine indexes them.
    Filled,
}

/// Where a relation's rows come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Provenance {
    /// What the engine gives for every file.
    Engine,
    /// The manifests of the project and the links between its files, read by a language.
    Manifests,
    /// The trees of the files, read by a language.
    Trees,
}

/// Relation lookup in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationLookup {
    /// Found.
    Found(Relation),
    /// No admitted relation has that name.
    NotARelation,
}

/// Whether a relation's rows are made from the notes the languages write of the files, for the project to read.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{Relation, RelationNotes},
///     description::interface::DescriptionServicePort,
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let description = composition::catalog(instrumentation::Off).description();
/// assert_eq!(description.needs_notes(Relation::SourceDependency), RelationNotes::Needed);
/// assert_eq!(description.needs_notes(Relation::Function), RelationNotes::Unneeded);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RelationNotes {
    /// The languages write their notes when a plan reads it.
    Needed,
    /// It needs no notes.
    Unneeded,
}

/// Relation promise in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationPromise {
    /// Baseline.
    Baseline,
    /// It is needed only when asked for.
    Optional(OptionalCapability),
}

/// How the rows of a filled relation grow with the file: what its catalog item declares as `size`.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{FactForm, Relation, RelationSize},
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let catalog = composition::catalog(instrumentation::Off);
/// assert!(matches!(catalog.fact_form(Relation::LanguageTarget), FactForm::Filled { size: RelationSize::PerFile, .. }));
/// assert!(matches!(catalog.fact_form(Relation::TokenLink), FactForm::Filled { size: RelationSize::PerElement, .. }));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RelationSize {
    /// A bounded number of rows for each element of the file.
    PerElement,
    /// At most one row for a file.
    PerFile,
    /// A row for a pair of elements: more than linear in the file.
    PerPair,
}

/// Which files a relation's rows are about: each file's own, or the project's as a whole.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     catalog::interface::CatalogServicePort,
///     catalog::types::{Relation, RowScope},
/// };
///
/// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
/// let catalog = composition::catalog(instrumentation::Off);
/// assert_eq!(catalog.scope_of(Relation::Function), RowScope::File);
/// assert_eq!(catalog.scope_of(Relation::PackageDependency), RowScope::Project);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowScope {
    /// Its rows are read for one file at a time.
    File,
    /// Its rows are read once, for the project.
    Project,
}

/// Expansions in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Expansions {
    /// Included.
    Included,
    /// Excluded.
    Excluded,
}

/// Tree coverage in the catalog contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TreeCoverage {
    /// Own tree.
    OwnTree,
    /// Not own tree.
    NotOwnTree,
}

/// The name of a relation as a file system names it: the folder of its item, of its fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Folder(&'static str);

impl From<&'static str> for Folder {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<Folder> for &'static str {
    fn from(value: Folder) -> Self {
        value.0
    }
}

/// The name a relation or a column is called in the query language, borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameRef<'a>(NameSpelling<'a>);

impl<'a> From<&'a str> for NameRef<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}
impl<'a> From<NameRef<'a>> for &'a str {
    fn from(value: NameRef<'a>) -> Self {
        value.0
    }
}
/// Attach the checked name ref representation.
pub(super) const fn wrap_name_ref(value: NameSpelling<'_>) -> NameRef<'_> {
    NameRef(value)
}

/// One entry of `NODE_COLUMNS`: a relation column and the tree node column it is read from.
#[derive(Debug)]
pub struct TreeColumn<C> {
    /// The relation's column.
    pub column: C,
    /// The tree's node column it reads.
    pub node: NodeColumn,
}
each_relation!(catalog_types);

/// Membership witness for a declared item. Only the encoder admits a populated row.
/// An external caller can obtain the empty witness, but cannot wrap a row for storage.
#[derive(Clone, Copy, Debug)]
pub struct CatalogMembership<Row = ()>(pub(crate) Row);

/// Capabilities that a language may elect to provide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OptionalCapability {
    /// The `binding_event` relation.
    BindingEvent,
    /// The `binding_read` relation.
    BindingRead,
    /// The `binding_use` relation.
    BindingUse,
    /// The `binding_resolution` relation.
    BindingResolution,
    /// The `lookup_scope` relation.
    LookupScope,
    /// The `binding_shadow` relation.
    BindingShadow,
    /// The `implicit_symbol` relation.
    ImplicitSymbol,
    /// The `qualified_name` relation.
    QualifiedName,
    /// The identifier relation.
    Identifier,
    /// The `expression_shape` relation.
    ExpressionShape,
    /// The `literal_properties` relation.
    LiteralProperties,
    /// The `function_terminal` relation.
    FunctionTerminal,
    /// The `expression_type` relation.
    ExpressionType,
    /// The `interpolated_string_literal` relation.
    InterpolatedStringLiteral,
    /// The `language_target` relation.
    LanguageTarget,
    /// The `compiler_feature` relation.
    CompilerFeature,
    /// The `annotation_evaluation` relation.
    AnnotationEvaluation,
    /// The `constant_key` relation.
    ConstantKey,
    /// The `format_parse` relation.
    FormatParse,
    /// The `format_field` relation.
    FormatField,
    /// The `brace_format_parse` relation.
    BraceFormatParse,
    /// The `brace_format_field` relation.
    BraceFormatField,
    /// The `raw_format_segment` relation.
    RawFormatSegment,
    /// The `raw_format_field` relation.
    RawFormatField,
    /// The `literal_expression_parse` relation.
    LiteralExpressionParse,
    /// The `standard_library_import` relation.
    StandardLibraryImport,
    /// The `bytes_literal` relation.
    BytesLiteral,
    /// The `format_specification` relation.
    FormatSpecification,
    /// The `embedded_expression` relation.
    EmbeddedExpression,
    /// The `numeric_literal` relation.
    NumericLiteral,
    /// The `token_link` relation.
    TokenLink,
    /// The `pattern_parse` relation.
    PatternParse,
    /// The `pattern_syntax` relation.
    PatternSyntax,
    /// The `pattern_child` relation.
    PatternChild,
    /// The `flow_edge` relation.
    FlowEdge,
    /// The `flow_block` relation.
    FlowBlock,
    /// The `flow_member` relation.
    FlowMember,
    /// The `flow_step` relation.
    FlowStep,
    /// The `attribute_path` relation.
    AttributePath,
    /// The `module_identity` relation.
    ModuleIdentity,
    /// The `project_namespace_membership` relation.
    ProjectNamespaceMembership,
    /// The `document_link` relation.
    DocumentLink,
    /// The `impl_block` relation.
    ImplBlock,
    /// The `type_bound` relation.
    TypeBound,
    /// The `filesystem_line` relation.
    FilesystemLine,
}

/// Placement and static reading strategy of a resolved catalog relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationShape {
    /// Catalog identity used for its columns.
    pub relation: Relation,
    /// Scope of the declared rows.
    pub scope: RowScope,
    /// Which tree data, if any, supply this relation.
    pub reading: TreeReading,
}

/// One static field before its closed vocabulary has been resolved.
#[derive(Clone, Copy, Debug)]
pub struct CatalogField {
    /// Column identity for metadata lookup.
    pub column: Column,
    /// Borrowed spelling in the catalog.
    pub name: NameRef<'static>,
    /// Physical type of the cell.
    pub kind: CellKind,
}

/// Complete lookup of a source name and its static scope and reading.
#[derive(strum::IntoStaticStr)]
pub(super) enum LookupPoint {
    /// Resolve a relation name, including a miss.
    #[strum(serialize = "relations.catalog.resolve")]
    Resolve,
}

/// Resolution of a source name in the built-in catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceLookup {
    /// The relation and the scope of its rows.
    Found(RelationShape),
    /// The name is not a built-in source.
    Missing,
}
