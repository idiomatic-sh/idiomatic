//! Checked cross-file input projections.
use super::types::ReadyEntryInput;
use crate::cross_file::concepts::framing::types::WorkEntry;
use crate::cross_file::concepts::readiness::types::CutPresence;
use crate::cross_file::constants::{MSG_MISSING_POPULATION_PREFIX, PROJECT_RELATION_LABEL};
use crate::cross_file::types::CrossFileAnswer;
use crate::cross_file::types::{CollectedPopulation, ProjectPopulationSlot};
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::RuleAnswer;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::{lower::types::BindingSlice, partition::types::RuleCut};
use ryo_programs::load::types::{ProgramCoverageView, ProgramCutView, Programs, RuleCoverage};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;
impl<A> From<(&WorkEntry, FileRefusal)> for CrossFileAnswer<A> {
    fn from((entry, refusal): (&WorkEntry, FileRefusal)) -> Self {
        CrossFileAnswer {
            request: entry.request,
            rule: entry.rule,
            answer: RuleAnswer::Refused(refusal),
            skipped: Box::new([]),
            partial: Box::new([]),
        }
    }
}
/// The closed population for this slot, absent for file-only inputs.
pub(super) struct ActiveProject<'a, K: Send + Sync + 'static>(
    pub(super) Option<&'a CollectedPopulation<K>>,
);
impl<'a, K: Send + Sync + 'static>
    TryFrom<(&'a [Arc<CollectedPopulation<K>>], &ProjectPopulationSlot)> for ActiveProject<'a, K>
{
    type Error = FileRefusal;
    fn try_from(
        (active_populations, selection): (
            &'a [Arc<CollectedPopulation<K>>],
            &ProjectPopulationSlot,
        ),
    ) -> Result<Self, Self::Error> {
        match selection {
            ProjectPopulationSlot::Active(slot) => match active_populations.get(usize::from(*slot))
            {
                Some(pop) => Ok(Self(Some(pop.as_ref()))),
                None => Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_MISSING_POPULATION_PREFIX}{PROJECT_RELATION_LABEL}"
                )))),
            },
            ProjectPopulationSlot::Refused(err) => Err(err.clone()),
            ProjectPopulationSlot::None => Ok(Self(None)),
        }
    }
}
/// A cut and its matching coverage for one selected binding.
pub(super) struct ReadPlan<'a>(
    pub(super) &'a RuleCut,
    pub(super) &'a RuleCoverage,
    pub(super) CutPresence,
);
impl<'a> TryFrom<(&'a Programs, RuleOrdinal, BindingSlice)> for ReadPlan<'a> {
    type Error = FileRefusal;
    fn try_from(
        (programs, rule, slice): (&'a Programs, RuleOrdinal, BindingSlice),
    ) -> Result<Self, Self::Error> {
        let cut = ProgramCutView::from((programs, rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?;
        let coverage = ProgramCoverageView::from((programs, rule, slice))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?;
        let presence = match cut {
            RuleCut::Split(_) => CutPresence::Split,
            RuleCut::FileLocal | RuleCut::ProjectOnly => CutPresence::Uncut,
        };
        Ok(Self(cut, coverage, presence))
    }
}

impl<S: Tables, H, O> Debug for ReadyEntryInput<'_, S, H, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ReadyEntryInput))
            .finish_non_exhaustive()
    }
}
