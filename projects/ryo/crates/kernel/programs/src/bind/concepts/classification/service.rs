//! Pure file-step input classification and ordinary input resolution helpers.

use super::types::{CatalogFacts, FilledCandidate};
use crate::bind::concepts::merge::service::{engine_supply, relation_index};
use crate::bind::concepts::merge::types::EngineSupply;
use crate::bind::types::{BindLanguage, InputSource, TreeNeed};
use crate::load::types::{RuleRefusal, Supply};
use ryo_operators::{HostedNumber, RelationInput};
use ryo_plan::{Plan, RelationSource, WorkerRule};
use ryo_relations::{FactForm, Relation, RelationName, RowScope, TreeReading};

/// Whether one tree capability is required by a binding's file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeedState {
    /// Not needed by any selected file step.
    Unneeded,
    /// Needed by at least one selected file step.
    Needed,
}

/// Accumulator for one binding's file-step classification.
pub(crate) struct StepScan {
    /// Filled relation candidates.
    pub filled: Vec<FilledCandidate>,
    /// Declared relation names read.
    pub declared: Vec<RelationName>,
    /// Hosted relation numbers read.
    pub hosted: Vec<HostedNumber>,
    /// Whether any base step requires node fields.
    pub fields: NeedState,
    /// Whether any step renders syntax text.
    pub render: NeedState,
    /// Whether any base step requires token or node words.
    pub words: NeedState,
}

/// Outcome of inspecting a base step before any catalog lookup.
pub(crate) enum BaseScanAction {
    /// Base was completely handled (hosted, given, observation, or declared).
    Handled,
    /// Base names a built-in catalog relation requiring catalog facts.
    NeedsCatalog(Relation),
}

/// Construct an empty [`StepScan`] accumulator.
pub(crate) fn new_step_scan() -> StepScan {
    StepScan {
        filled: Vec::new(),
        declared: Vec::new(),
        hosted: Vec::new(),
        fields: NeedState::Unneeded,
        render: NeedState::Unneeded,
        words: NeedState::Unneeded,
    }
}

/// Build canonical deduplicated tree needs from the scanned flags.
pub(crate) fn collect_tree_needs(scan: &StepScan) -> Box<[TreeNeed]> {
    let mut needs = Vec::new();
    if scan.fields == NeedState::Needed {
        needs.push(TreeNeed::Fields);
    }
    if scan.render == NeedState::Needed {
        needs.push(TreeNeed::Render);
    }
    if scan.words == NeedState::Needed {
        needs.push(TreeNeed::Words);
    }
    needs.into_boxed_slice()
}

/// Classify one ordinary unaliased catalog base against its catalog facts and language supplies.
pub(crate) fn classify_catalog_base(
    facts: &CatalogFacts,
    language: BindLanguage<'_>,
    input: RelationInput,
    relation: Relation,
    name: &RelationName,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
) -> Result<(), RuleRefusal> {
    let index = usize::from(relation_index(input));
    if facts.scope == RowScope::Project {
        return Err(RuleRefusal::ProjectFacts { name: name.clone() });
    }
    match facts.reading {
        TreeReading::Nodes | TreeReading::TokenLinks => scan.words = NeedState::Needed,
        TreeReading::Edges => scan.fields = NeedState::Needed,
        TreeReading::Places | TreeReading::Filled => {}
    }
    if engine_supply(relation) == EngineSupply::Filesystem {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        if !scan.filled.iter().any(|entry| entry.relation == relation) {
            scan.filled.push(FilledCandidate { input, relation });
        }
        return Ok(());
    }
    let is_filled = match language {
        BindLanguage::Unclaimed => matches!(facts.form, FactForm::Filled { .. }),
        BindLanguage::Claimed(linked) => {
            let supply = linked
                .supplies
                .iter()
                .find(|entry| entry.relation == relation)
                .map(|entry| entry.supply);
            match supply {
                Some(Supply::Embedded) => false,
                Some(Supply::Filled) => true,
                Some(Supply::Tree | Supply::Unavailable) | None => {
                    matches!(facts.form, FactForm::Filled { .. })
                }
            }
        }
    };
    if is_filled {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        if !scan.filled.iter().any(|entry| entry.relation == relation) {
            scan.filled.push(FilledCandidate { input, relation });
        }
    } else if let Some(slot) = inputs.get_mut(index) {
        *slot = InputSource::Absent;
    } else {
        // Input index outside the plan's relation table requires no slot update.
    }
    Ok(())
}

/// Handle non-catalog base sources (hosted, given, observation, declared) or request catalog lookup.
pub(crate) fn scan_non_catalog_base_step(
    plan: &Plan,
    worker: &WorkerRule,
    language: BindLanguage<'_>,
    input: RelationInput,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
) -> Result<BaseScanAction, RuleRefusal> {
    let input_index = usize::from(relation_index(input));
    let Some(plan_rel) = plan.relations.get(input_index) else {
        return Err(RuleRefusal::NoEngineSchema);
    };
    if let RelationSource::Hosted(number) = plan_rel.source {
        if !scan.hosted.contains(&number) {
            scan.hosted.push(number);
        }
        if let Some(slot) = inputs.get_mut(input_index) {
            *slot = InputSource::Hosted(number);
        }
        return Ok(BaseScanAction::Handled);
    }
    if worker.given.iter().any(|given| given.relation == input) {
        return Ok(BaseScanAction::Handled);
    }
    match plan_rel.source {
        RelationSource::Hosted(_) | RelationSource::Observation(_) => Ok(BaseScanAction::Handled),
        RelationSource::Declared => {
            let declared_by_language = match language {
                BindLanguage::Unclaimed => false,
                BindLanguage::Claimed(linked) => linked
                    .declares
                    .iter()
                    .any(|declared| declared.name == plan_rel.name),
            };
            if !declared_by_language {
                return Err(RuleRefusal::UnknownRelation {
                    name: plan_rel.name.clone(),
                });
            }
            if !scan.declared.contains(&plan_rel.name) {
                scan.declared.push(plan_rel.name.clone());
            }
            if let Some(slot) = inputs.get_mut(input_index) {
                *slot = InputSource::Named(plan_rel.name.clone());
            }
            Ok(BaseScanAction::Handled)
        }
        RelationSource::Catalog(relation) => Ok(BaseScanAction::NeedsCatalog(relation)),
    }
}
