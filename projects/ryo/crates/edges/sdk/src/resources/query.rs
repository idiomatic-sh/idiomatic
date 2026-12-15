//! `query`: one module per entry, and the vocabulary types its callers construct and inspect.
pub use crate::domain::capacity::types::Workers;
pub use crate::domain::language::errors::RegistrationError;
pub use cache::interface::CacheEntryServicePort;
pub use cache::types::CacheAdapter;
pub use lint::interface::LintEntryServicePort;
pub use lint::types::Linter;
pub use report::interface::ReportEntryServicePort;
pub use report::types::ReportAdapter;
pub use run::connections::{DefaultScheduler, InstrumentsOff, SequentialScheduler};
pub use run::interface::RunEntryServicePort;
pub use run::types::{Runner, WorkerPool};
pub use ryo_engine::ProviderFault;
pub use ryo_language::{
    EntryObservation, FilePath, FixedNamesError, GivenProjectInventory, LanguageConnection,
    ObservedEntryState, OrdinaryRegistration as ProviderRegistrar, PrimaryFileRole,
    ProjectInventoryCompleteness, ProjectSearchScope, Recognition, SourcePath,
};
use ryo_operators::{OperatorCatalog as _, OperatorCatalogService, OperatorItems};
pub use ryo_operators::{OperatorName, OperatorWord, ParameterName, StepCount, StepScope};
pub use ryo_plan::lower::errors::RuleIdSchemaError;
pub use ryo_plan::lower::types::{RuleId, WrittenText};
pub use ryo_query::{
    CacheError, CaseSource, Cell, ClosedInventory, Corpus, CorpusListing, EmittedColumn,
    EmittedRow, ExecutablePermission, FileSize, FlagState, Glob, GlobRefusal, GlobSchema, Heading,
    HostCell, HostNumber, HostRelation, HostRow, HostRowNumber, HostText, Line, LineColumn,
    MemoryBudget, MemoryBytes, Message, NamedQuery, ObservationBinding, ParameterCell,
    ParameterNumber, ParameterNumbers, ParameterTable, ParameterText, ParameterValue,
    PathGlobsError, PathList, Place, Port, ProducerSelection, ProjectAuthorityInputs,
    QueryApplicability, QueryError, QueryReport, QueryRequest, ReadFailure, RepositorySource,
    RowKey, RowLimit, RowsError, RowsError as RunError, RunReport, RunRequest, SchedulerError,
    SchedulerOutboundPort, SkipReason, Skipped, Slot, SourceLanguage, SourceText, TabularRow,
    Unknown, Unread, Unreadable, WorkerCount,
};
pub use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, LanguageName,
    RelationName,
};
pub use ryo_ryoql::{
    Attribution, BoundObservationInput, ByteOffset, CatalogContent, NamedRelationSchema,
    ObservationBindingName, ObservationColumn, ObservationName, QueryBundleError,
    QueryModuleCatalog, QueryModuleSource, QueryOrigin, QuerySpan, QueryText, QueryView,
    RefusalMessage, RefusedKind, RefusedQuery, RyoQlQuery,
};
pub use ryo_table::table::types::{
    ByteSpan, CellKind, ColumnName, Count, Offset, RowCount, ShapeColumn,
};
pub use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
pub use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};
pub use types::{
    LanguageRegistrations, query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
pub use validate::Validator;
pub use validate::interface::ValidateEntryServicePort;

pub mod cache;
pub(crate) mod lint;
pub mod report;
pub(crate) mod run;
mod types;
pub(crate) mod validate;

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or display the returned operator spelling"]
pub fn operator_word(name: OperatorName) -> OperatorWord<'static> {
    OperatorCatalogService::new(OperatorItems::all(), InstrumentsOff).word(name)
}
