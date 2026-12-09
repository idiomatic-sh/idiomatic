//! Expansion service: lowers a pack's rules and fragments into numbered, hash-consed steps.

use crate::expansion::concepts::pack::service::expand_pack_inner;
use crate::expansion::concepts::state::service::hash_call;
use crate::expansion::constants::{ROWS_IN, ROWS_OUT};
use crate::expansion::interface::{Expand, ExpandRequest, ExpansionContext};
use crate::expansion::types::{ExpandedPack, ExpansionAccess, InternedStep, SharedSteps, Steps};
use crate::lower::constants::PlanPoint;
use crate::lower::types::RuleEmit;
use crate::partition::types::BaseUse;
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{
    OperatorCall, OperatorCatalog, OperatorFault, OperatorLookup, OperatorName, OperatorWord,
    RuleOrdinal, StepInputs, StepNumber,
};
use ryo_relations::{Catalog, FactForm, HostKind, NameRef, Relation, RelationLookup, RowScope};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};
use ryo_tree::Presence;

/// Lends typed calls in step order so a pass can inspect their payloads.
#[must_use = "Inspecting calls without using them has no effect."]
pub fn calls(steps: &Steps) -> &[OperatorCall] {
    &steps.as_ref().calls
}

/// Lends the current reader list for an input so the cut can follow its consumers.
#[must_use = "Inspecting readers without using them has no effect."]
pub fn readers(steps: &Steps, step: StepNumber) -> &[StepNumber] {
    steps
        .as_ref()
        .readers
        .get(usize::from(step))
        .map_or(&[], Vec::as_slice)
}

/// Lends the admitted output shape so frontiers can retain computed columns.
#[must_use = "Inspecting shape without using it has no effect."]
pub fn shape(steps: &Steps, step: StepNumber) -> &Shape {
    let inner = steps.as_ref();
    inner
        .shapes
        .get(usize::from(step))
        .unwrap_or(&inner.empty_shape)
}

/// Reports emit use even for a step with readers so passes protect observable results.
#[must_use = "Inspecting emit presence without using it has no effect."]
pub fn emitted(steps: &Steps, step: StepNumber) -> Presence {
    steps
        .as_ref()
        .emitted
        .get(usize::from(step))
        .copied()
        .unwrap_or(Presence::Absent)
}

/// Lends this rule's emit to classify its locality.
#[must_use = "Inspecting rule emit without using it has no effect."]
pub fn emit(steps: &Steps, rule: RuleOrdinal) -> &RuleEmit {
    let inner = steps.as_ref();
    inner.emits.get(&rule).unwrap_or(&inner.unwritten)
}

/// Lends direct base uses in operand order so partition can distinguish their provenance.
#[must_use = "Inspecting base uses without using them has no effect."]
pub fn bases(steps: &Steps, step: StepNumber) -> &[BaseUse] {
    steps
        .as_ref()
        .bases
        .get(usize::from(step))
        .map_or(&[], Vec::as_slice)
}

/// Installs a shape-preserving rewrite and updates both sides of the affected edges.
pub fn replace(steps: &mut Steps, step: StepNumber, call: OperatorCall, inputs: StepInputs) {
    let inner = steps.as_mut();
    let place = usize::from(step);
    let Some(slot) = inner.calls.get_mut(place) else {
        return;
    };
    *slot = call;
    let previous = inner
        .inputs
        .get_mut(place)
        .map(|existing| std::mem::replace(existing, inputs.0.clone()))
        .unwrap_or_default();
    for old_input in previous {
        if let Some(consumers) = inner.readers.get_mut(usize::from(old_input)) {
            consumers.retain(|&reader| reader != step);
        }
    }
    for new_input in inputs.0 {
        if let Some(consumers) = inner.readers.get_mut(usize::from(new_input))
            && !consumers.contains(&step)
        {
            consumers.push(step);
        }
    }
}

/// Concrete internal [`Expand`] service instrumented by `I`.
pub(crate) struct ExpansionService<I> {
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<I> ExpansionService<I> {
    /// Construct the expansion service with its measuring adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<C, O> ExpansionContext for ExpansionAccess<'_, C, O>
where
    C: Catalog,
    O: OperatorCatalog,
{
    fn relation_named(&self, name: NameRef<'_>) -> RelationLookup {
        self.catalog.relation_named(name)
    }

    fn catalog_relation_shape(&self, relation: Relation) -> Shape {
        let columns: Vec<ShapeColumn> = self
            .catalog
            .columns(relation)
            .iter()
            .map(|&col| {
                let col_name: &str = self.catalog.column_name(col).into();
                ShapeColumn {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: self.catalog.kind(col),
                }
            })
            .collect();
        Shape::from(columns)
    }

    fn relation_scope(&self, relation: Relation) -> RowScope {
        self.catalog.scope_of(relation)
    }

    fn relation_fact_form(&self, relation: Relation) -> FactForm {
        self.catalog.fact_form(relation)
    }

    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        self.catalog.host_cell_kind(kind)
    }

    fn operator_word(&self, name: OperatorName) -> OperatorWord<'static> {
        self.operators.word(name)
    }

    fn find_operator(&self, word: OperatorWord<'_>) -> OperatorLookup {
        self.operators.find(word)
    }

    fn operator_inputs(&self, call: &OperatorCall) -> StepInputs {
        self.operators.inputs(call)
    }

    fn operator_shape(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<Shape, OperatorFault> {
        self.operators.shape(call, inputs)
    }
}

impl<I> Expand for ExpansionService<I>
where
    I: Instruments,
{
    fn expand<E>(&self, request: ExpandRequest<'_, E>) -> ExpandedPack
    where
        E: ExpansionContext,
    {
        let start = self.instruments.enter(PlanPoint::Expansion.into());
        let rules_in = request.pack.rules.len();
        let pack = expand_pack_inner(&request);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(rules_in).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(pack.steps.as_ref().calls.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
        pack
    }
}

/// Intern one call into [`SharedSteps`] after remapping its input step ordinals.
pub(crate) fn append_shared(
    shared: &mut SharedSteps,
    call: &OperatorCall,
    map: impl Fn(StepNumber) -> StepNumber,
) -> StepNumber {
    let mapped = remap_call(call, map);
    intern_shared(shared, mapped)
}

/// Hash-cons `call` into `shared`, returning its dense [`StepNumber`].
pub(crate) fn intern_shared(shared: &mut SharedSteps, call: OperatorCall) -> StepNumber {
    let hash = hash_call(&shared.hasher, &call);
    if let Some(entry) = shared.numbers.find(hash.0, |candidate| {
        shared
            .steps
            .get(usize::from(candidate.step))
            .is_some_and(|existing| *existing == call)
    }) {
        return entry.step;
    }
    let step = StepNumber::from(shared.steps.len());
    shared.steps.push(call);
    let _entry = shared
        .numbers
        .insert_unique(hash.0, InternedStep { hash, step }, |entry| entry.hash.0);
    step
}

/// Remap every input [`StepNumber`] inside an [`OperatorCall`].
pub(crate) fn remap_call(
    call: &OperatorCall,
    map: impl Fn(StepNumber) -> StepNumber,
) -> OperatorCall {
    let mut out = call.clone();
    match &mut out {
        OperatorCall::Base(_) | OperatorCall::Rows(_) => {}
        OperatorCall::Select(select) => {
            for source in &mut select.sources {
                source.step = map(source.step);
            }
        }
        OperatorCall::Union(args) => {
            args.left = map(args.left);
            args.right = map(args.right);
        }
        OperatorCall::Antijoin(args) => {
            args.left = map(args.left);
            args.right = map(args.right);
        }
        OperatorCall::AsOf(args) => {
            args.left = map(args.left);
            args.right = map(args.right);
        }
        OperatorCall::OrderedMatch(args) => {
            args.left = map(args.left);
            args.right = map(args.right);
        }
        OperatorCall::Axis(args) => {
            args.from = map(args.from);
            args.relation = map(args.relation);
            args.domain = map(args.domain);
        }
        OperatorCall::Closure(args) | OperatorCall::Follow(args) => {
            args.edges = map(args.edges);
        }
        OperatorCall::Cycles(args) => {
            args.edges = map(args.edges);
        }
        OperatorCall::OrderedDfs(args) => {
            args.from = map(args.from);
            args.edges = map(args.edges);
        }
        OperatorCall::Worklist(args) => {
            args.from = map(args.from);
            args.edges = map(args.edges);
            args.lattice = map(args.lattice);
            for input in &mut args.written_inputs.0 {
                *input = map(*input);
            }
        }
        OperatorCall::Difference(args) | OperatorCall::Intersection(args) => {
            args.left = map(args.left);
            args.right = map(args.right);
            for input in &mut args.written_inputs.0 {
                *input = map(*input);
            }
        }
        OperatorCall::GroupCount(args) => args.from = map(args.from),
        OperatorCall::GroupDigest(args) => args.from = map(args.from),
        OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => args.from = map(args.from),
        OperatorCall::GroupOrdinal(args) => args.from = map(args.from),
        OperatorCall::Order(args) => args.from = map(args.from),
        OperatorCall::Project(args) => args.from = map(args.from),
        OperatorCall::Extend(args) => args.from = map(args.from),
        OperatorCall::Rank(args) => args.from = map(args.from),
        OperatorCall::Words(args) => args.from = map(args.from),
        OperatorCall::SpanBounds(args) => args.from = map(args.from),
        OperatorCall::SpanBetween(args) => args.from = map(args.from),
        OperatorCall::Replace(args) => args.from = map(args.from),
        OperatorCall::SourceMatches(args) => args.from = map(args.from),
        OperatorCall::Capture(args) => args.from = map(args.from),
        OperatorCall::FitsRendered(args) => args.from = map(args.from),
        OperatorCall::RenderSyntax(args) => args.from = map(args.from),
        OperatorCall::Prefixes(args) => args.from = map(args.from),
        OperatorCall::SubtreeClass(args) => {
            args.from = map(args.from);
            args.relation = map(args.relation);
            args.labels = map(args.labels);
            args.leaves = map(args.leaves);
        }
    }
    out
}
