//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.
use super::interface::StateServicePort;
use super::types::StepRemap;
use crate::expansion::concepts::state::types::{
    FragmentAlias, ModuleRef, PackExpander, ProgramScope, StepBinding, StepLookup,
};
use crate::expansion::types::{ExpandedFailure, InternedStep, SharedSteps, StepHash};
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::PackRule;
use crate::partition::types::BaseUse;
use hashbrown::{DefaultHashBuilder, HashMap};
use instrumentation::Instruments;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::program::types::ImportDeclaration;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::types::Presence;
use std::hash::{BuildHasher as _, Hash as _, Hasher};

/// Hash one [`OperatorCall`] with `hasher`.
fn hash_call(hasher: &DefaultHashBuilder, call: &OperatorCall) -> StepHash {
    let mut state = hasher.build_hasher();
    call.hash(&mut state);
    StepHash(Hasher::finish(&state))
}

/// Construct the import and parameter bindings for each rule.
#[derive(Clone, Debug)]
pub(super) struct StateService<I> {
    /// Shared with the expansion service.
    instruments: I,
}
impl<I: Instruments> StateService<I> {
    /// Bind rule scope construction to the selected instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> StateServicePort for StateService<I> {
    fn remap_call(&self, call: &OperatorCall, mapping: StepRemap<'_>) -> OperatorCall {
        let map = |src: StepNumber| match mapping {
            StepRemap::Compact(numbers) => numbers
                .get(usize::from(src))
                .copied()
                .unwrap_or_else(|| StepNumber::from(0_usize)),
            StepRemap::Erased => StepNumber::from(0_usize),
            StepRemap::Rebuilt(numbers) => {
                let resolved = numbers.get(usize::from(src)).copied();
                debug_assert!(
                    resolved.is_some(),
                    "topologically validated step input must already be remapped"
                );
                resolved.unwrap_or(src)
            }
        };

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
            OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
                args.from = map(args.from)
            }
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

    fn intern_shared(&self, shared: &mut SharedSteps, call: OperatorCall) -> StepNumber {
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

    fn append_shared(
        &self,
        shared: &mut SharedSteps,
        call: &OperatorCall,
        mapping: StepRemap<'_>,
    ) -> StepNumber {
        let mapped = self.remap_call(call, mapping);
        self.intern_shared(shared, mapped)
    }

    /// Build an import alias -> module id map from a document's imports.
    fn import_scope<'p>(&self, imports: &'p [ImportDeclaration]) -> ProgramScope<'p> {
        let imports = imports
            .iter()
            .map(|import| {
                (
                    FragmentAlias(import.alias.as_ref()),
                    ModuleRef(import.module.as_ref()),
                )
            })
            .collect();
        ProgramScope {
            imports,
            steps: HashMap::new(),
            parameters: HashMap::new(),
        }
    }
    /// Look up a local step name in `scope`.
    fn lookup_step(
        &self,
        scope: &ProgramScope<'_>,
        name: StepBinding<'_>,
    ) -> Result<StepNumber, PlanLoweringError> {
        scope
            .steps
            .get(&name)
            .copied()
            .ok_or_else(|| PlanLoweringError::UnknownStep(WrittenText::from(name.0.to_owned())))
    }
    /// Reuse an admitted call or retain its hash for insertion after admission.
    fn inspect_step(&self, expander: &PackExpander<'_>, call: &OperatorCall) -> StepLookup {
        let hash = hash_call(&expander.hasher, call);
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
            .map_or(StepLookup::Vacant(hash), |entry| {
                StepLookup::Admitted(entry.step)
            })
    }
    /// Record an already-admitted step into `expander` and its hash-cons table.
    fn record_admitted_step(
        &self,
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
    fn prepare_rule_scope<'p>(
        &self,
        rule: &PackRule,
        program: &'p WrittenProgram,
    ) -> Result<ProgramScope<'p>, ExpandedFailure> {
        let point = concat!(module_path!(), stringify!(::prepare_rule_scope)).into();
        self.instruments.measure(point, || {
            let mut scope = self.import_scope(&program.imports);
            let given_params = rule.context.parameters.get(&rule.rule);
            for decl in &program.parameters {
                let spelling: &str = decl.parameter.as_ref();
                let param = ParameterName::from(spelling.to_owned());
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
