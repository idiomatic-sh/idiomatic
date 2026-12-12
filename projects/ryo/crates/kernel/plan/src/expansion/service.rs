//! Expansion service: lowers a pack's rules and fragments into numbered, hash-consed steps.

use crate::expansion::concepts::arguments::service::CallArguments;
use crate::expansion::concepts::filters::service::{
    lower_constant, lower_select_condition, lower_selected_columns,
};
use crate::expansion::concepts::join::service::lower_join_select;
use crate::expansion::concepts::operators::service::OperatorCalls;
use crate::expansion::concepts::pack::service::{PackOutputs, new_expander, record_rule, rollback};
use crate::expansion::concepts::relations::service::{
    classify_unbound_step, context_table_call, describe_declared_or_bound, intern_relation,
    observation_producer_steps, producer_select,
};
use crate::expansion::concepts::state::service::{
    RuleScopes, arg_key_ref, col_num, find_existing_step, hash_call, input_shapes_for, lookup_step,
    operator_spelling, record_admitted_step, relation_key_ref, step_binding,
};
use crate::expansion::concepts::state::types::{
    ArgKey, ArgKeyRef, FragmentAlias, FragmentInstance, LoweredArg, LoweredArgValue, ModuleId,
    ModuleRef, ObservationVisibility, OperatorSpelling, PackExpander, ProgramScope,
    RelationDescriptor, RelationKeyRef, RelationLen, ResolvedRelation, RollbackMark, ShapeSlot,
    StepBinding, StepLen, UnboundStepKind,
};
use crate::expansion::concepts::statements::service::{
    build_fragment_scope, lookup_fragment, lower_fragment_parameters, require_named_arg,
};
use crate::expansion::constants::{ARG_FROM, ARG_LEFT, ARG_RIGHT, RELATION_ARGUMENTS};
use crate::expansion::interface::{Expand, ExpandRequest};
use crate::expansion::types::{ExpandedFailure, ExpandedPack, Steps};
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::lower::types::{
    PackRule, PlanLoweringError, RelationSource, RuleContext, RuleEmit, WrittenText,
};
use crate::partition::types::BaseUse;
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{
    CountMark, HostedNumber, OperatorCall, OperatorCatalog, OperatorLookup, OperatorName,
    OperatorWord, ProbeMark, RuleOrdinal, SelectArguments, SelectSource, StepInputs, StepNumber,
    UnionArguments,
};
use ryo_relations::{Catalog, HostedRelation, NameRef, Relation, RelationLookup};
use ryo_ryoql::check::service::observation_name_text;
use ryo_ryoql::parse::service::{program as shared_program, text as unread_text};
use ryo_ryoql::syntax::service::{
    argument_name_text, operation_name_text, step_spelling_text, word_text_text,
    written_literal_text, written_name_text, written_relation_text,
};
use ryo_ryoql::{
    Argument, ArgumentValue, Attribution, Call, Expression, FragmentProgram, Joining, LetStep,
    QuerySource, QuerySpan, RuleProgram, Select, SourceReference, WrittenProgram,
};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};
use ryo_tree::Presence;

/// Borrowed call-site details for inlining one imported fragment.
struct FragmentCall<'p> {
    /// Imported module identifier.
    name: ModuleRef<'p>,
    /// Parsed fragment program.
    fragment: &'p FragmentProgram,
    /// Call-site arguments.
    arguments: &'p [Argument],
    /// Enclosing attribution.
    origin: &'p Attribution,
    /// Call-site span.
    span: QuerySpan,
}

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

/// Concrete [`Expand`] service backed by injected collaborators and `Instruments`.
#[derive(Debug)]
pub struct ExpansionService<C, O, I> {
    /// Built-in relation catalog.
    catalog: C,
    /// Operator catalog.
    operators: O,
    /// Resolve observations and written output columns.
    outputs: PackOutputs<I>,
    /// Bind imported modules and rule parameters.
    scopes: RuleScopes<I>,
    /// Build typed invocations after resolving inputs.
    calls: OperatorCalls<I>,
    /// Select the last value of each named argument.
    arguments: CallArguments<I>,
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<C, O, I> ExpansionService<C, O, I>
where
    C: Catalog,
    O: OperatorCatalog,
    I: Instruments,
{
    /// Construct the expansion service with its collaborators and measuring adapter.
    #[must_use = "Constructing ExpansionService has no effect unless the service is used."]
    pub fn new(catalog: C, operators: O, instruments: I) -> Self {
        Self {
            catalog,
            arguments: CallArguments::new(instruments.clone()),
            calls: OperatorCalls::new(instruments.clone()),
            scopes: RuleScopes::new(instruments.clone()),
            outputs: PackOutputs::new(instruments.clone()),
            operators,
            instruments,
        }
    }

    /// Run the two-pass expansion (producers first, then deferred observers) for one pack.
    fn expand_pack_inner(&self, request: &ExpandRequest<'_>) -> ExpandedPack {
        let file_inventory = if let RelationLookup::Found(rel) = self.catalog.relation_named(
            NameRef::from(crate::partition::constants::FILE_INVENTORY_NAME),
        ) {
            Some(rel)
        } else {
            None
        };
        let mut expander = new_expander(request, file_inventory);
        let mut rules = Vec::new();
        let mut unplanned = Vec::new();
        let mut deferred: Vec<&PackRule> = Vec::new();

        for rule in &request.pack.rules {
            let mark = RollbackMark {
                step_count: StepLen(expander.steps.as_ref().calls.len()),
                relation_count: RelationLen(expander.relations.len()),
            };
            let lowered = self.lower_pack_rule(&mut expander, rule);
            if let Err(ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(name))) = &lowered
                && rule.context.observations.iter().any(|obs| {
                    let obs_name: &str = observation_name_text(&obs.name).into();
                    obs_name == name.as_ref()
                })
            {
                rollback(&mut expander, &mark);
                deferred.push(rule);
                continue;
            }
            record_rule(&mut expander, &mut rules, &mut unplanned, rule, lowered);
        }

        expander.observations_open = ObservationVisibility::Open;
        for rule in deferred {
            let lowered = self.lower_pack_rule(&mut expander, rule);
            record_rule(&mut expander, &mut rules, &mut unplanned, rule, lowered);
        }

        ExpandedPack {
            steps: expander.steps,
            relations: expander.relations,
            rules,
            unplanned,
        }
    }

    /// Lower one [`PackRule`] into its [`RuleEmit`], recording any declared observations.
    fn lower_pack_rule(
        &self,
        expander: &mut PackExpander<'_>,
        rule: &PackRule,
    ) -> Result<RuleEmit, ExpandedFailure> {
        match &rule.program {
            RuleProgram::Parsed(shared) => {
                self.lower_written_program(expander, rule, shared_program(shared))
            }
            RuleProgram::Unread(why) => {
                let reason: &str = unread_text(why).into();
                Err(ExpandedFailure::Lowering(PlanLoweringError::Unread(
                    WrittenText::from(reason.to_owned()),
                )))
            }
        }
    }

    /// Lower a parsed [`WrittenProgram`] for `rule`.
    fn lower_written_program(
        &self,
        expander: &mut PackExpander<'_>,
        rule: &PackRule,
        program: &WrittenProgram,
    ) -> Result<RuleEmit, ExpandedFailure> {
        let mut scope = self.scopes.prepare_rule_scope(rule, program)?;
        self.lower_lets(
            expander,
            &mut scope,
            &rule.context,
            &program.steps,
            &program.emit_origin,
        )?;
        self.outputs
            .finish_written_program(expander, &scope, rule, program)
    }

    /// Append (or hash-cons) a step, admitting its output shape via `self.operators.shape`.
    fn push_step(
        &self,
        expander: &mut PackExpander<'_>,
        call: OperatorCall,
        base_use: Option<BaseUse>,
        base_shape: Option<Shape>,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        let hash = hash_call(&expander.hasher, &call);
        if let Some(existing) = find_existing_step(expander, hash, &call) {
            return Ok(existing);
        }
        let step_inputs = self.operators.inputs(&call);
        let step_num = StepNumber::from(expander.steps.as_ref().calls.len());
        let admitted_shape = if let Some(explicit) = base_shape {
            explicit
        } else {
            let input_shapes = input_shapes_for(expander, &step_inputs);
            self.operators
                .shape(&call, &input_shapes)
                .map_err(|fault| ExpandedFailure::Admission {
                    step: step_num,
                    origin: origin.clone(),
                    span,
                    fault,
                })?
        };
        Ok(record_admitted_step(
            expander,
            hash,
            call,
            step_inputs,
            admitted_shape,
            base_use,
        ))
    }

    /// Build the admitted [`Shape`] for a built-in catalog relation.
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

    /// Resolve a relation base name to either a context table `rows` step or a `Base(RelationInput)`.
    fn lower_base(
        &self,
        expander: &mut PackExpander<'_>,
        context: &RuleContext,
        relation_name: RelationKeyRef<'_>,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        if let Some(table) = context
            .tables
            .iter()
            .find(|table| table.relation.as_ref() == relation_name.0)
        {
            return self.push_step(
                expander,
                context_table_call(table),
                None,
                None,
                origin,
                span,
            );
        }
        let resolved = self.resolve_relation(expander, relation_name)?;
        self.push_step(
            expander,
            OperatorCall::Base(resolved.input),
            Some(resolved.base_use),
            Some(resolved.shape),
            origin,
            span,
        )
    }

    /// Resolve a relation name against catalog, declared, hosted, or bound observations.
    fn resolve_relation(
        &self,
        expander: &mut PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<ResolvedRelation, ExpandedFailure> {
        let descriptor = self.describe_relation(expander, name)?;
        Ok(intern_relation(expander, name, descriptor))
    }

    /// Look up relation provenance and column shape across catalog, declared, hosted, and bound sources.
    fn describe_relation(
        &self,
        expander: &PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<RelationDescriptor, ExpandedFailure> {
        if let RelationLookup::Found(rel) = self.catalog.relation_named(NameRef::from(name.0)) {
            return Ok(RelationDescriptor {
                source: RelationSource::Catalog(rel),
                base_use: BaseUse::Catalog {
                    relation: rel,
                    scope: self.catalog.scope_of(rel),
                    form: self.catalog.fact_form(rel),
                },
                shape: self.catalog_relation_shape(rel),
            });
        }
        if let Some(descriptor) = describe_declared_or_bound(expander, name) {
            return Ok(descriptor);
        }
        if let Some((idx, host)) = expander
            .hosted
            .iter()
            .enumerate()
            .find(|(_, item)| item.name.as_ref() == name.0)
        {
            return Ok(self.describe_hosted(ShapeSlot(idx), host));
        }
        Err(ExpandedFailure::Lowering(
            PlanLoweringError::RelationArgument(WrittenText::from(name.0.to_owned())),
        ))
    }

    /// Describe one hosted relation's provenance, file columns, and admitted shape.
    fn describe_hosted(&self, index: ShapeSlot, host: &HostedRelation) -> RelationDescriptor {
        let host_num = HostedNumber::from(u32::try_from(index.0).unwrap_or(u32::MAX));
        let mut file_cols = Vec::new();
        let mut columns = Vec::with_capacity(host.columns.len());
        for (col_idx, col) in host.columns.iter().enumerate() {
            let kind = self.catalog.host_cell_kind(col.kind);
            if kind == CellKind::File {
                file_cols.push(col_num(ShapeSlot(col_idx)));
            }
            columns.push(ShapeColumn {
                name: ColumnName::from(col.name.as_ref().to_owned()),
                kind,
            });
        }
        RelationDescriptor {
            source: RelationSource::Hosted(host_num),
            base_use: BaseUse::Hosted {
                host: host_num,
                file_columns: file_cols.into_boxed_slice(),
            },
            shape: Shape::from(columns),
        }
    }

    /// Resolve a step name or a rule observation (union of surviving producer outputs).
    fn lower_step_named(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        context: &RuleContext,
        name: StepBinding<'_>,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        if let Ok(step) = lookup_step(scope, name) {
            return Ok(step);
        }
        let seen = match classify_unbound_step(expander, context, name) {
            UnboundStepKind::BoundObservation => {
                return self.lower_base(expander, context, RelationKeyRef(name.0), origin, span);
            }
            UnboundStepKind::Unknown => {
                return lookup_step(scope, name).map_err(ExpandedFailure::Lowering);
            }
            UnboundStepKind::RuleObservation(seen) => seen,
        };
        let mut parts = Vec::new();
        for output in observation_producer_steps(expander, seen) {
            let projected = producer_select(output, &seen.columns);
            parts.push(self.push_step(expander, projected, None, None, origin, span)?);
        }
        match parts.as_slice() {
            [] => Err(ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(
                WrittenText::from(name.0.to_owned()),
            ))),
            [only] => Ok(*only),
            [first, second, rest @ ..] => {
                let call = OperatorCall::Union(UnionArguments {
                    left: *first,
                    right: *second,
                    extra: rest.to_vec(),
                });
                self.push_step(expander, call, None, None, origin, span)
            }
        }
    }

    /// Lower a relation-valued call argument (`"relation"`, bare word, or step name).
    fn lower_relation_arg(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        context: &RuleContext,
        value: &ArgumentValue,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        match value {
            ArgumentValue::Text(relation) => self.lower_base(
                expander,
                context,
                relation_key_ref(written_literal_text(relation)),
                origin,
                span,
            ),
            ArgumentValue::Word(word) => self.lower_step_named(
                expander,
                scope,
                context,
                step_binding(word_text_text(word)),
                origin,
                span,
            ),
            ArgumentValue::Step(name) => self.lower_step_named(
                expander,
                scope,
                context,
                step_binding(step_spelling_text(&name.0)),
                origin,
                span,
            ),
            ArgumentValue::Number(_)
            | ArgumentValue::Parameter(_)
            | ArgumentValue::List(_)
            | ArgumentValue::Map(_) => Err(ExpandedFailure::Lowering(
                PlanLoweringError::RelationArgument(WrittenText::from(format!("{value:?}"))),
            )),
        }
    }

    /// Lower every `let` statement in order, recording each bound step name.
    fn lower_lets<'p>(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &mut ProgramScope<'p>,
        context: &RuleContext,
        lets: &'p [LetStep],
        origin: &Attribution,
    ) -> Result<(), ExpandedFailure> {
        for step in lets {
            let step_num = self.lower_expression(
                expander,
                scope,
                context,
                &step.expression,
                origin,
                step.span,
            )?;
            let name = step_binding(step_spelling_text(&step.name.0));
            let _prev = scope.steps.insert(name, step_num);
        }
        Ok(())
    }

    /// Lower one `let` expression (`Select` or `Call`).
    fn lower_expression<'p>(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'p>,
        context: &RuleContext,
        written: &'p Expression,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        match written {
            Expression::Select(select) => {
                self.lower_select(expander, scope, context, select, origin, span)
            }
            Expression::Call(call) => self.lower_call(expander, scope, context, call, origin),
        }
    }

    /// Lower a `select` expression into an [`OperatorCall::Select`] step.
    fn lower_select(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        context: &RuleContext,
        select: &Select,
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        let columns = lower_selected_columns(&select.columns, &scope.parameters)
            .map_err(ExpandedFailure::Lowering)?;
        let mut sources =
            vec![self.lower_source(expander, scope, context, &select.from, origin)?];
        if let Joining::Joined(join) = &select.join {
            sources.push(self.lower_source(expander, scope, context, &join.source, origin)?);
        }
        let condition =
            lower_select_condition(select, &scope.parameters).map_err(ExpandedFailure::Lowering)?;
        let call = OperatorCall::Select(SelectArguments {
            sources,
            columns,
            condition,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        self.push_step(expander, call, None, None, origin, span)
    }

    /// Lower one source reference of a `select` (`"relation"` or earlier step).
    fn lower_source(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        context: &RuleContext,
        source: &QuerySource,
        origin: &Attribution,
    ) -> Result<SelectSource, ExpandedFailure> {
        let step = match &source.reference {
            SourceReference::Relation(relation) => self.lower_base(
                expander,
                context,
                relation_key_ref(written_relation_text(relation)),
                origin,
                source.span,
            )?,
            SourceReference::Step(name) => self.lower_step_named(
                expander,
                scope,
                context,
                step_binding(step_spelling_text(&name.0)),
                origin,
                source.span,
            )?,
        };
        Ok(SelectSource {
            step,
            alias: source.alias.clone(),
        })
    }

    /// Lower a `Call` expression: imported fragment, `join(...)`, or one of the catalog operators.
    fn lower_call<'p>(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'p>,
        context: &RuleContext,
        call: &'p Call,
        origin: &Attribution,
    ) -> Result<StepNumber, ExpandedFailure> {
        let operator = operator_spelling(operation_name_text(&call.name));
        if let Some(&fragment_id) = scope.imports.get(&FragmentAlias(operator.0)) {
            let program = lookup_fragment(expander.fragments, fragment_id)?;
            let invocation = FragmentCall {
                name: fragment_id,
                fragment: program,
                arguments: &call.arguments,
                origin,
                span: call.span,
            };
            return self.inline_fragment(expander, scope, context, &invocation);
        }
        let op_lookup = self.operators.find(OperatorWord::from(operator.0));
        if matches!(op_lookup, OperatorLookup::Named(OperatorName::Join)) {
            return self.lower_join_call(
                expander,
                scope,
                context,
                &call.arguments,
                origin,
                call.span,
            );
        }
        let is_rows = matches!(op_lookup, OperatorLookup::Named(OperatorName::Rows));
        let deduped = self.arguments.deduplicate_args(&call.arguments);
        let mut lowered_args = Vec::with_capacity(deduped.len());
        let mut written_inputs = Vec::new();
        for arg in deduped {
            let name = arg_key_ref(argument_name_text(&arg.name));
            let value = if RELATION_ARGUMENTS.contains(&name.0) && !(name.0 == ARG_FROM && is_rows)
            {
                let step = self
                    .lower_relation_arg(expander, scope, context, &arg.value, origin, call.span)?;
                written_inputs.push(step);
                LoweredArgValue::Step(step)
            } else {
                let val = lower_constant(&arg.value, &scope.parameters)
                    .map_err(ExpandedFailure::Lowering)?;
                LoweredArgValue::Constant(val)
            };
            lowered_args.push(LoweredArg {
                name: ArgKey(name.0.to_owned()),
                value,
            });
        }
        let op_call = self
            .calls
            .build_operator_call(op_lookup, operator, lowered_args, written_inputs)
            .map_err(ExpandedFailure::Lowering)?;
        self.push_step(expander, op_call, None, None, origin, call.span)
    }

    /// Lower a `join(left=..., right=..., left-on=..., right-on=..., output=...)` call into a `Select`.
    fn lower_join_call(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        context: &RuleContext,
        arguments: &[Argument],
        origin: &Attribution,
        span: QuerySpan,
    ) -> Result<StepNumber, ExpandedFailure> {
        let left = self.lower_relation_arg(
            expander,
            scope,
            context,
            require_named_arg(arguments, ArgKeyRef(ARG_LEFT))?,
            origin,
            span,
        )?;
        let right = self.lower_relation_arg(
            expander,
            scope,
            context,
            require_named_arg(arguments, ArgKeyRef(ARG_RIGHT))?,
            origin,
            span,
        )?;
        let join_word = OperatorSpelling(self.operators.word(OperatorName::Join).into());
        let call = lower_join_select(join_word, left, right, arguments, scope)?;
        self.push_step(expander, call, None, None, origin, span)
    }

    /// Inline an imported fragment with memoization on `(fragment, inputs, values)`.
    fn inline_fragment<'p>(
        &self,
        expander: &mut PackExpander<'_>,
        caller: &ProgramScope<'p>,
        context: &RuleContext,
        invocation: &FragmentCall<'p>,
    ) -> Result<StepNumber, ExpandedFailure> {
        let fragment = invocation.fragment;
        let mut inputs = Vec::with_capacity(fragment.inputs.len());
        for input in &fragment.inputs {
            let input_name = arg_key_ref(written_name_text(&input.name));
            let arg = require_named_arg(invocation.arguments, input_name)?;
            inputs.push(self.lower_relation_arg(
                expander,
                caller,
                context,
                arg,
                invocation.origin,
                invocation.span,
            )?);
        }
        let values = lower_fragment_parameters(fragment, invocation.arguments, caller)?;
        let shareable = context.tables.is_empty() && context.observations.is_empty();
        let instance = FragmentInstance {
            fragment: ModuleId(invocation.name.0.to_owned()),
            inputs,
            values,
        };
        if shareable && let Some(&cached) = expander.instances.get(&instance) {
            return Ok(cached);
        }
        let mut inner_scope = build_fragment_scope(fragment, &instance);
        self.lower_lets(
            expander,
            &mut inner_scope,
            context,
            &fragment.steps,
            invocation.origin,
        )?;
        let result_name = step_binding(step_spelling_text(&fragment.result.step.0));
        let result_step =
            lookup_step(&inner_scope, result_name).map_err(ExpandedFailure::Lowering)?;
        if shareable {
            let _prev = expander.instances.insert(instance, result_step);
        }
        Ok(result_step)
    }
}

impl<C, O, I> Expand for ExpansionService<C, O, I>
where
    C: Catalog + Send + Sync,
    O: OperatorCatalog + Send + Sync,
    I: Instruments,
{
    fn expand(&self, request: ExpandRequest<'_>) -> ExpandedPack {
        let start = self.instruments.enter(PlanPoint::Expansion.into());
        let rules_in = request.pack.rules.len();
        let pack = self.expand_pack_inner(&request);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PlanCount::RowsIn.into(),
                    value: u64::try_from(rules_in).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: PlanCount::RowsOut.into(),
                    value: u64::try_from(pack.steps.as_ref().calls.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
        pack
    }
}
