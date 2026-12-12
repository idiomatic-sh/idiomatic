//! Intermediate records produced while classifying selected file-phase inputs.

use crate::bind::types::{BoundCrossing, InputSource, TreeNeed};
use crate::load::types::CompactCatalog;
use ryo_operators::{HostedNumber, RelationInput, RuleOrdinal};
use ryo_plan::{BindingNumber, PlanEmit, RuleCut};
use ryo_relations::{FactForm, Relation, RelationName, RowScope, TreeReading};

/// Catalog metadata queried for one base relation during binding classification.
pub(crate) struct CatalogFacts {
    /// Whether rows belong to one file or the whole project.
    pub scope: RowScope,
    /// Tree reading requirements for the relation.
    pub reading: TreeReading,
    /// Native vs filled fact representation.
    pub form: FactForm,
}

/// Candidate filled catalog relation collected before demand extraction from the merged plan.
pub(crate) struct FilledCandidate {
    /// Lowered relation input slot for matching `InputDemand.input`.
    pub input: RelationInput,
    /// Built-in catalog relation.
    pub relation: Relation,
}

/// Surviving binding awaiting merged `Lower::logical` + `Prepare::prepare`.
pub(crate) struct PreparedAttempt {
    /// Original load ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
    /// Effective cut for the selected slice.
    pub cut: RuleCut,
    /// Emit descriptor from the lowered rule.
    pub emit: PlanEmit,
    /// Filled catalog relations selected during file steps.
    pub filled: Vec<FilledCandidate>,
    /// Language-declared relations selected during file steps.
    pub declared: Vec<RelationName>,
    /// Canonical tree needs of selected file steps.
    pub tree: Box<[TreeNeed]>,
    /// Hosted declarations read during selected file steps.
    pub hosted: Vec<HostedNumber>,
    /// Crossing filter keys interned into the lent owner dictionary.
    pub crossings: Box<[BoundCrossing]>,
}

/// Mutable state accumulated across bindings during one `Bind::bind` call.
pub(crate) struct BindAccum<'a> {
    /// Active compacted catalog plan for the bindings.
    pub merge_plan: Option<&'a CompactCatalog>,
    /// Classified ordinary inputs indexed by relation input.
    pub inputs: Vec<InputSource>,
}
