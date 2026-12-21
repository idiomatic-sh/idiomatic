//! Cross-file view projections and measurement vocabulary.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, COUNT_RULE_ORDINAL, POINT_BUDGET_CHECK, POINT_CARRY_JOIN,
    POINT_CROSS_FILE, POINT_CROSS_FILE_EVALUATE_BINDING, POINT_EVALUATE_BIND_HOSTED,
    POINT_EVALUATE_FRAME, POINT_EVALUATE_MEMO_HIT, POINT_EVALUATE_MEMO_MISS,
    POINT_EVALUATE_PROGRAM, POINT_EVALUATE_PUBLISH, POINT_EVALUATE_SETUP, POINT_JOINED_INPUTS,
    POINT_JOINED_NUMBER, POINT_LAST_READER_COUNT, POINT_LAST_READER_RELEASE, POINT_LOCATE,
    POINT_LOCATE_NEXT_FILE, POINT_POPULATION_COLLECT, POINT_POPULATION_ENTRIES,
    POINT_POPULATION_FILE_TABLES, POINT_POPULATION_FILES, POINT_POPULATION_NUMBERS,
    POINT_POPULATION_OBSERVE, POINT_POPULATION_PROVIDER, POINT_PROJECT_POPULATION, POINT_RECEIVE,
    POINT_REPEATS_PRIOR, POINT_SHARE, POINT_SPREAD, POINT_SPREAD_JOB, WIRE_OUTCOME_EXCEEDS,
    WIRE_OUTCOME_FITS, WIRE_OUTCOME_READ_ERROR,
};
use super::types::{ClosedPopulations, ProjectAuthority};
use super::types::{CollectedPopulation, OwnedAuthority};
use super::types::{CrossFileAnswers, CrossFilePoint, CrossFileRun, Handovers, ProjectInputs};
use core::fmt::{Debug, Formatter, Result as FmtResult};

use super::types::{CrossFileAnswer, CrossFileOutcome, CrossFileRequest, RequestFile};

use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::author::types::SourcePath;
use ryo_relations::cells::types::FileId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

impl From<CrossFilePoint> for PointName {
    fn from(value: CrossFilePoint) -> Self {
        match value {
            CrossFilePoint::ProjectPopulation => {
                const { instrumentation::point_literal(POINT_PROJECT_POPULATION) }
            }
            CrossFilePoint::BudgetCheck => {
                const { instrumentation::point_literal(POINT_BUDGET_CHECK) }
            }
            CrossFilePoint::PopulationFiles => {
                const { instrumentation::point_literal(POINT_POPULATION_FILES) }
            }
            CrossFilePoint::PopulationEntries => {
                const { instrumentation::point_literal(POINT_POPULATION_ENTRIES) }
            }
            CrossFilePoint::PopulationObserve => {
                const { instrumentation::point_literal(POINT_POPULATION_OBSERVE) }
            }
            CrossFilePoint::PopulationNumbers => {
                const { instrumentation::point_literal(POINT_POPULATION_NUMBERS) }
            }
            CrossFilePoint::PopulationProvider => {
                const { instrumentation::point_literal(POINT_POPULATION_PROVIDER) }
            }
            CrossFilePoint::PopulationCollect => {
                const { instrumentation::point_literal(POINT_POPULATION_COLLECT) }
            }
            CrossFilePoint::PopulationFileTables => {
                const { instrumentation::point_literal(POINT_POPULATION_FILE_TABLES) }
            }
            CrossFilePoint::Receive => const { instrumentation::point_literal(POINT_RECEIVE) },
            CrossFilePoint::CrossFile => const { instrumentation::point_literal(POINT_CROSS_FILE) },
            CrossFilePoint::CarryJoin => const { instrumentation::point_literal(POINT_CARRY_JOIN) },
            CrossFilePoint::LastReaderCount => {
                const { instrumentation::point_literal(POINT_LAST_READER_COUNT) }
            }
            CrossFilePoint::JoinedInputs => {
                const { instrumentation::point_literal(POINT_JOINED_INPUTS) }
            }
            CrossFilePoint::RepeatsPrior => {
                const { instrumentation::point_literal(POINT_REPEATS_PRIOR) }
            }
            CrossFilePoint::JoinedNumber => {
                const { instrumentation::point_literal(POINT_JOINED_NUMBER) }
            }
            CrossFilePoint::EvaluateBinding => {
                const { instrumentation::point_literal(POINT_CROSS_FILE_EVALUATE_BINDING) }
            }
            CrossFilePoint::EvaluateProgram => {
                const { instrumentation::point_literal(POINT_EVALUATE_PROGRAM) }
            }
            CrossFilePoint::EvaluateBindHosted => {
                const { instrumentation::point_literal(POINT_EVALUATE_BIND_HOSTED) }
            }
            CrossFilePoint::EvaluateSetup => {
                const { instrumentation::point_literal(POINT_EVALUATE_SETUP) }
            }
            CrossFilePoint::EvaluateMemoHit => {
                const { instrumentation::point_literal(POINT_EVALUATE_MEMO_HIT) }
            }
            CrossFilePoint::EvaluateMemoMiss => {
                const { instrumentation::point_literal(POINT_EVALUATE_MEMO_MISS) }
            }
            CrossFilePoint::EvaluateFrame => {
                const { instrumentation::point_literal(POINT_EVALUATE_FRAME) }
            }
            CrossFilePoint::EvaluatePublish => {
                const { instrumentation::point_literal(POINT_EVALUATE_PUBLISH) }
            }
            CrossFilePoint::Locate => const { instrumentation::point_literal(POINT_LOCATE) },
            CrossFilePoint::LastReaderRelease => {
                const { instrumentation::point_literal(POINT_LAST_READER_RELEASE) }
            }
            CrossFilePoint::Spread => const { instrumentation::point_literal(POINT_SPREAD) },
            CrossFilePoint::SpreadJob => const { instrumentation::point_literal(POINT_SPREAD_JOB) },
            CrossFilePoint::Share => const { instrumentation::point_literal(POINT_SHARE) },
            CrossFilePoint::LocateNextFile => {
                const { instrumentation::point_literal(POINT_LOCATE_NEXT_FILE) }
            }
        }
    }
}

impl From<CrossFileCount> for CountName {
    fn from(value: CrossFileCount) -> Self {
        match value {
            CrossFileCount::RuleOrdinal => {
                const { instrumentation::count_literal(COUNT_RULE_ORDINAL) }
            }
            CrossFileCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            CrossFileCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl From<CrossFileOutcome> for OutcomeName {
    fn from(value: CrossFileOutcome) -> Self {
        match value {
            CrossFileOutcome::Fits => const { instrumentation::outcome_literal(WIRE_OUTCOME_FITS) },
            CrossFileOutcome::Exceeds => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_EXCEEDS) }
            }
            CrossFileOutcome::ReadError => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_READ_ERROR) }
            }
        }
    }
}

impl<S> Debug for Handovers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_tuple(stringify!(Handovers))
            .field(&self.0.len())
            .finish()
    }
}

impl Debug for ProjectInputs<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ProjectInputs))
            .field(stringify!(root), &self.root)
            .field(stringify!(authority), &self.authority)
            .field(stringify!(root_check), &self.root_check)
            .field(stringify!(inventory), &self.inventory.len())
            .field(stringify!(scope), &self.scope)
            .finish_non_exhaustive()
    }
}

impl<'r> From<&'r RequestFile<'_>> for SourcePath<'r> {
    fn from(file: &'r RequestFile<'_>) -> Self {
        match file {
            RequestFile::Read { path, .. }
            | RequestFile::OnDisk { path, .. }
            | RequestFile::Absent { path, .. } => *path,
            RequestFile::Unread { refused, .. } => SourcePath::from(refused.path.as_ref()),
        }
    }
}

impl AsRef<FileId> for RequestFile<'_> {
    fn as_ref(&self) -> &FileId {
        match self {
            RequestFile::Read { file, .. }
            | RequestFile::OnDisk { file, .. }
            | RequestFile::Unread { file, .. }
            | RequestFile::Absent { file, .. } => file,
        }
    }
}

impl<H, O> Debug for CrossFileRequest<'_, H, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileRequest))
            .field(stringify!(request), &self.request)
            .field(stringify!(rules), &self.rules.len())
            .field(stringify!(inventory_files), &self.inventory_files.len())
            .field(stringify!(files), &self.files.len())
            .field(stringify!(hosted), &self.hosted.len())
            .finish_non_exhaustive()
    }
}

impl<H, O> Debug for CrossFileRun<'_, H, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileRun))
            .field(stringify!(requests), &self.requests.len())
            .field(stringify!(bindings), &self.bindings.len())
            .field(stringify!(registered_work), &self.registered_work)
            .finish()
    }
}

impl<A> Debug for CrossFileAnswer<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileAnswer))
            .field(stringify!(request), &self.request)
            .field(stringify!(rule), &self.rule)
            .field(stringify!(answer), &self.answer)
            .field(stringify!(skipped), &self.skipped)
            .field(stringify!(partial), &self.partial)
            .finish()
    }
}

impl<A> Debug for CrossFileAnswers<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileAnswers))
            .field(stringify!(rules), &self.rules.len())
            .field(stringify!(dependencies), &self.dependencies.len())
            .field(stringify!(unread), &self.unread.len())
            .finish()
    }
}
/// Closed vocabulary of cross-file measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CrossFileCount {
    /// Input rows, blocks, or inventory entries.
    RowsIn,
    /// Output rows, blocks, or per-file rules.
    RowsOut,
    /// Canonical binding index.
    RuleOrdinal,
}

impl From<ProjectAuthority<'_>> for OwnedAuthority {
    fn from(authority: ProjectAuthority<'_>) -> Self {
        match authority {
            ProjectAuthority::Given => Self::Given,
            ProjectAuthority::Disk(path) => Self::Disk(path.to_path_buf()),
        }
    }
}

impl<K> Debug for CollectedPopulation<K>
where
    K: Send + Sync + 'static,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CollectedPopulation))
            .field(stringify!(tables), &self.tables.len())
            .field(stringify!(paths), &self.paths.len())
            .finish_non_exhaustive()
    }
}

impl<K> Debug for ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ClosedPopulations))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}

impl<K> Default for ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
