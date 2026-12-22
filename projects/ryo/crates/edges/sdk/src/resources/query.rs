//! `query`: one module per entry, and the vocabulary types its callers construct and inspect.

pub use crate::domain::bundle::types::{
    LanguageBundleServicePort as LanguageBundle, LinterCache, LinterPool,
};
pub use crate::domain::catalog::types::{
    CatalogText, ColumnDescription, FieldRequirement, GrammarProduction, GrammarProductions,
    LanguageReading, LanguageSkip, LanguageSkips, LinkedLanguage, LinkedLanguages,
    OperatorDescription, OperatorField, OperatorLookup, OperatorSummaries, OperatorSummary,
    RelationDescription, RelationLookup, RelationReading, RelationSummaries, RelationSummary,
};
pub use crate::domain::language::types::{WorkerFactories, WorkerNames};
pub use crate::domain::query::types::{
    Cell, CellNode, CellNumber, CellText, FlagState, NodeFile, RyoQlQuery, Slot,
};
pub use cache::errors::CacheError;
pub use cache::interface::CacheEntryServicePort;
pub use cache::types::CacheAdapter;
pub use lint::errors::{LintError, LintError as QueryError, PathGlobsError};
pub use lint::interface::LintEntryServicePort;
pub use lint::types::{
    CaseSource, ClosedInventory, Corpus, CorpusListing, EmittedColumn, EmittedRow,
    ExecutablePermission, Glob, GlobSchema, HostCell, HostNumber, HostRelation, HostRow, HostText,
    LintOutcomes, Linter, Message, NamedQuery, ObservationBinding, ParameterCell, ParameterNumber,
    ParameterNumbers, ParameterTable, ParameterText, ParameterValue, PathList, Port,
    ProducerSelection, ProjectAuthorityInputs, QueryApplicability, QueryReport, QueryRequest,
    QueryRequests, ReadFailure, RepositorySource, RowKey, RuleId, RuleIdSchema, SkipReason,
    Skipped, SourceLanguage, SourceText, Unknown, Unread,
};
pub use report::interface::ReportEntryServicePort;
pub use report::types::ReportAdapter;
pub use run::errors::{RegistrationError, RunError, RunError as RowsError, SchedulerError};
pub use run::interface::RunEntryServicePort;
pub use run::types::{
    BasisPoints, Heading, LanguageRegistrations, MemoryBudget, MemoryBytes, ProviderWiring,
    RowLimit, RunReport, RunRequest, Runner, TabularRow, WorkerCount, WorkerPool, Workers,
};
pub use ryo_language::author::errors::FixedNamesError;
pub use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntryState, PrimaryFileRole,
    ProjectInventoryCompleteness, ProjectSearchScope, RootPath, SourcePath,
};
pub use ryo_language::connection::types::{LanguageBuild, LanguageConnection, Recognition};
pub use ryo_operators::operands::types::ParameterName;
pub use ryo_operators::operator_catalog::types::{OperatorName, OperatorWord};
pub use ryo_operators::prepare::types::StepScope;
pub use ryo_operators::run::types::StepCount;
pub use ryo_plan::lower::errors::{RuleIdSchemaError, WrittenText};
pub use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, LanguageName,
    RelationName,
};
pub use ryo_ryoql::check::types::{
    BoundObservationInput, NamedRelationSchema, ObservationBindingName, ObservationColumn,
    RefusedKind, RefusedQuery,
};
pub use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, ObservationName, QueryOrigin, QuerySpan, QueryText, QueryView,
    RefusalMessage,
};
pub use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
pub use ryo_table::table::types::{
    ByteSpan, CellKind, ColumnName, Count, Offset, RowCount, ShapeColumn,
};
pub use ryo_tree::locate::types::{Line, LineColumn, Place};
pub use validate::errors::ValidateError;
pub use validate::interface::ValidateEntryServicePort;
pub use validate::types::{
    QueryBundleSchema, QueryCatalogSchema, QueryModuleCatalog, QueryModuleSchema,
    QueryModuleSource, QueryTextSchema, ValidateReport, ValidateRequest, Validator,
};

pub mod cache;
pub(crate) mod lint;
mod macros;
pub mod report;
pub(crate) mod run;
pub(crate) mod types;
pub(crate) mod validate;
