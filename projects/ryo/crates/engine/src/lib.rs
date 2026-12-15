#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Cross-file evaluation: handover transfer, project population joining, last-reader release,
/// repeat memoization, rule budgets, and shard spreading.
pub mod cross_file;
/// Per-file scanning: call preparation, worker setup, screening pass, lazy fills, answers, and carry.
pub mod scan;
/// File screening: owner-side screen preparation and two-pass per-file screening.
pub mod screen;

pub use cross_file::concepts::budget::interface::RuleBudget;
pub use cross_file::concepts::budget::service::UnboundedBudget;
pub use cross_file::concepts::carry::types::{FileHandover, Handover, TransferVocabulary};
pub use cross_file::concepts::missing::interface::MissingContribution;
pub use cross_file::concepts::population::interface::{BuildPopulation, PopulationFactory};
pub use cross_file::concepts::population::service::{
    PopulationParts, ProjectPopulationFactory, ProjectPopulationService,
};
pub use cross_file::concepts::population::types::{ClosedPopulations, ProjectPopulation};
pub use cross_file::concepts::source_read::interface::CrossFileSource;
pub use cross_file::concepts::source_read::types::ProjectSource;
pub use cross_file::concepts::spread::interface::CrossFileSpread;
pub use cross_file::concepts::spread::service::SerialSpread;
pub use cross_file::concepts::spread::types::{CrossFileJobs, JobAnswers};
pub use cross_file::errors::CrossFileError;
pub use cross_file::interface::CrossFile;
pub use cross_file::service::{CrossFileEnv, CrossFileParts, CrossFileService};
pub use cross_file::types::{
    BudgetCheck, ClosedRule, CrossFileAnswer, CrossFileAnswers, CrossFileOutcome, CrossFilePartial,
    CrossFileRequest, CrossFileRun, Handovers, PartialPlace, ProjectAuthority, ProjectInputs,
    ProjectReach, ProjectRoot, RequestDependencies, RequestFile, RequestUnread, ShardCount,
    ShardOrdinal,
};
pub use ryo_tree::tree_read::types::Presence;
pub use scan::concepts::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerText, AnswerWord,
    AnswerWords, AnswerWordsRead, NodeOrigin, PublishAnswers, RowKeeping,
};
pub use scan::concepts::completeness::service::CompletenessService;
pub use scan::concepts::completeness::types::{IncompleteRead, IncompleteScope};
pub use scan::concepts::crossing_origins::interface::ProjectTables;
pub use scan::concepts::crossing_origins::types::{
    CarriedBlock, CarriedInput, CarrySource, CarryTable, CrossingOutput, CutFrontier,
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
pub use scan::concepts::fact_access::interface::FactAccess;
pub use scan::concepts::fact_access::types::NoFactSource;
pub use scan::concepts::file_lend::interface::WholeFileOpeners;
pub use scan::concepts::file_relations::interface::HostTables;
pub use scan::concepts::file_relations::types::HostValue;
pub use scan::concepts::file_visit::types::{FrozenScan, ScanScratch, SharedScan};
pub use scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, PartialRead, PartialRelation, RuleAnswer, RuleCount,
    RuleOutcome, ScanCounters, ScanResult,
};
pub use scan::concepts::screening_pass::interface::ScreeningPass;
pub use scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
pub use scan::concepts::screening_pass::types::{FileLend, LentWalk, ScreenedFile, ScreenedRule};
pub use scan::errors::{
    BindingRefusal, FileRefusal, PartialCause, ProjectRefusal, ProviderFault, ScanError,
};
pub use scan::interface::{CrossFileSink, Scan, ScanWorkers, WorkerState};
pub use scan::service::{ScanEnv, ScanParts, ScanService};
pub use scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, HostSource, InputReadFailure, JobRules, ManifestRole, ProjectNotes, RequestPlace,
    ScanBinding, ScanFile, ScanInputs, ScanLanguage, ScanLoad, ScanTarget, SelectionNumber,
    SyntaxGate,
};
pub use screen::concepts::clauses::interface::Clauses;
pub use screen::concepts::clauses::service::ClausesService;
pub use screen::concepts::compile::types::WitnessProgram;
pub use screen::concepts::cost::interface::Price;
pub use screen::concepts::cost::service::PriceService;
pub use screen::concepts::cost::types::WitnessFamily;
pub use screen::concepts::evaluate::interface::WitnessRun;
pub use screen::concepts::evaluate::service::WitnessRunService;
pub use screen::concepts::exact::interface::ExactAnalysis;
pub use screen::concepts::exact::service::ExactService;
pub use screen::concepts::exact::types::LocationColumn;
pub use screen::concepts::proved_nodes::interface::ProvedNodes;
pub use screen::concepts::screen_plan::interface::ScreenPlan;
pub use screen::concepts::screen_results::interface::ScreenResults;
pub use screen::interface::{Screen, ScreenFile};
pub use screen::service::{ScreenEnv, ScreenParts, ScreenService};
pub use screen::types::{
    Availability, Completeness, DomainDemand, Facts, LocatedNodes, NodeSet, Numbering, Occupancy,
    Offered, ParseRecovery, PositionWords, ProjectionCoverage, RelationOffer, RowsKnown,
    ScreenLanguage, ScreenRequirements, ScreenScratch, ScreenTarget, ScreenWord, Screens, Verdict,
    WordMatch, WordScan,
};
