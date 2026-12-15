//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.

use crate::expansion::concepts::state::types::{
    ArgKeyRef, FragmentAlias, ModuleRef, OperatorSpelling, PackExpander, ProgramScope,
    RelationKeyRef, ShapeSlot, StepBinding,
};
use crate::expansion::types::{ExpandedFailure, InternedStep, SharedSteps, StepHash};
use crate::lower::types::{PackRule, PlanLoweringError, WrittenText};
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::{OperatorCall, ParameterName, StepInputs, StepNumber};
use ryo_ryoql::ryo_ql_syntax::service::{
    written_literal_text, written_name_text, written_parameter_text,
};
use ryo_ryoql::{ImportDeclaration, QueryView, WrittenProgram};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_tree::tree_read::types::Presence;
use std::hash::{BuildHasher as _, Hash as _};

/// Hash one [`OperatorCall`] with `hasher`.
pub(crate) fn hash_call(hasher: &hashbrown::DefaultHashBuilder, call: &OperatorCall) -> StepHash {
    let mut state = hasher.build_hasher();
    call.hash(&mut state);
    StepHash(std::hash::Hasher::finish(&state))
}

/// Build an import alias -> module id map from a document's imports.
pub(crate) fn collect_imports(
    imports: &[ImportDeclaration],
) -> hashbrown::HashMap<FragmentAlias<'_>, ModuleRef<'_>> {
    imports
        .iter()
        .map(|import| {
            (
                FragmentAlias(written_name_text(&import.alias).into()),
                ModuleRef(written_literal_text(&import.module).into()),
            )
        })
        .collect()
}

/// Look up a local step name in `scope`.
pub(crate) fn lookup_step(
    scope: &ProgramScope<'_>,
    name: StepBinding<'_>,
) -> Result<StepNumber, PlanLoweringError> {
    scope
        .steps
        .get(&name)
        .copied()
        .ok_or_else(|| PlanLoweringError::UnknownStep(WrittenText::from(name.0.to_owned())))
}

/// Convert a zero-based [`ShapeSlot`] into a [`ColumnNumber`].
pub(crate) fn col_num(slot: ShapeSlot) -> ColumnNumber {
    ColumnNumber::from(u32::try_from(slot.0).unwrap_or(u32::MAX))
}

/// Convert a [`QueryView`] into an owned [`ParameterName`].
pub(crate) fn parameter_name(view: QueryView<'_>) -> ParameterName {
    let text: &str = view.into();
    ParameterName::from(text.to_owned())
}

/// Convert a [`QueryView`] into a borrowed [`StepBinding`].
pub(crate) fn step_binding(view: QueryView<'_>) -> StepBinding<'_> {
    StepBinding(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`ArgKeyRef`].
pub(crate) fn arg_key_ref(view: QueryView<'_>) -> ArgKeyRef<'_> {
    ArgKeyRef(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`OperatorSpelling`].
pub(crate) fn operator_spelling(view: QueryView<'_>) -> OperatorSpelling<'_> {
    OperatorSpelling(view.into())
}

/// Convert a [`QueryView`] into a borrowed [`RelationKeyRef`].
pub(crate) fn relation_key_ref(view: QueryView<'_>) -> RelationKeyRef<'_> {
    RelationKeyRef(view.into())
}

/// Return the already-interned step ordinal if `call` is present in `expander`.
pub(crate) fn find_existing_step(
    expander: &PackExpander<'_>,
    hash: StepHash,
    call: &OperatorCall,
) -> Option<StepNumber> {
    expander
        .numbers
        .find(hash.0, |candidate| {
            expander
                .steps
                .as_ref()
                .calls
                .get(usize::from(candidate.step))
                .is_some_and(|existing| existing == call)
        })
        .map(|entry| entry.step)
}

/// Collect borrowed input shapes for `step_inputs` from `expander`.
pub(crate) fn input_shapes_for<'a>(
    expander: &'a PackExpander<'_>,
    step_inputs: &StepInputs,
) -> Vec<&'a Shape> {
    let inner = expander.steps.as_ref();
    step_inputs
        .0
        .iter()
        .map(|&src| {
            inner
                .shapes
                .get(usize::from(src))
                .unwrap_or(&inner.empty_shape)
        })
        .collect()
}

/// Record an already-admitted step into `expander` and its hash-cons table.
pub(crate) fn record_admitted_step(
    expander: &mut PackExpander<'_>,
    hash: StepHash,
    call: OperatorCall,
    step_inputs: StepInputs,
    admitted_shape: Shape,
    base_use: Option<BaseUse>,
) -> StepNumber {
    let step_num = StepNumber::from(expander.steps.as_ref().calls.len());
    let inner = expander.steps.as_mut();
    inner.calls.push(call);
    inner.shapes.push(admitted_shape);
    inner.emitted.push(Presence::Absent);
    inner.bases.push(base_use.into_iter().collect());
    inner.readers.push(Vec::new());
    for &src in &step_inputs.0 {
        if let Some(consumers) = inner.readers.get_mut(usize::from(src))
            && !consumers.contains(&step_num)
        {
            consumers.push(step_num);
        }
    }
    inner.inputs.push(step_inputs.0);
    let _entry = expander.numbers.insert_unique(
        hash.0,
        InternedStep {
            hash,
            step: step_num,
        },
        |entry| entry.hash.0,
    );
    step_num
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
            for extra in &mut args.extra {
                *extra = map(*extra);
            }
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

/// Construct the import and parameter bindings for each rule.
#[derive(Debug)]
pub(crate) struct RuleScopes<I> {
    /// Shared with the expansion service.
    instruments: I,
}
impl<I: Instruments> RuleScopes<I> {
    /// Bind rule scope construction to the selected instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Bind a rule's imports and declared parameter values into a fresh [`ProgramScope`].
    pub(crate) fn prepare_rule_scope<'p>(
        &self,
        rule: &PackRule,
        program: &'p WrittenProgram,
    ) -> Result<ProgramScope<'p>, ExpandedFailure> {
        let point = concat!(module_path!(), stringify!(::prepare_rule_scope)).into();
        self.instruments.measure(point, || {
            let mut scope = ProgramScope {
                imports: collect_imports(&program.imports),
                steps: hashbrown::HashMap::new(),
                parameters: hashbrown::HashMap::new(),
            };
            let given_params = rule.context.parameters.get(&rule.rule);
            for decl in &program.parameters {
                let param = parameter_name(written_parameter_text(&decl.parameter));
                let value = given_params
                    .and_then(|map| map.get(&param))
                    .ok_or_else(|| {
                        ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
                            param.as_ref().to_owned(),
                        )))
                    })?;
                drop(scope.parameters.insert(param, value.clone()));
            }
            Ok(scope)
        })
    }
}
