//! Front checks composed with the caller's syntax, relation catalog, operator catalog and instruments.
use super::{
    errors::CheckError,
    interface::Check,
    types::{
        BoundObservationInput, CheckedQuery, ObservationBindingName, ObservationName, QueryRequest,
        QuerySummary,
    },
};
use crate::binding::service::bind_arguments;
use crate::binding::types::BoundArguments;
use crate::checking::service::FragmentChecker;
use crate::checking::types::{FragmentChecks, ImportIndex};
use crate::conditions::service::ConditionSites;
use crate::expanding::service::{
    ExpansionState, FragmentInvocation, PreparedRootLink, RemapContext, RootLink, contract,
    identities,
};
use crate::linking::errors::LinkingError;
use crate::linking::service::{located, source_id, trace_site};
use crate::observation_inputs::errors::ObservationInputsError;
use crate::observation_inputs::service::LocalInputs;
use crate::operation_shapes::service::{is_input, record_unique_relation, shape_for};
use crate::operation_shapes::types::{ArgumentRole, OperationShape};
use crate::parse::types::{ParsedModules, RyoqlOutcome, RyoqlPoint};
use crate::program::service::{identified, identity_of, shared_trace, spelling};
use crate::program::types::{FragmentProgram, LetStep, ParameterDeclaration, WrittenProgram};
use crate::query_syntax::types::{
    ArgumentValue, Call, Columns, Expression, Joining, QuerySource, Select, SourceReference,
};
use crate::query_tokens::types::{
    Attribution, Linking, OperationName, QueryOrigin, QuerySourceId, QuerySpan, QueryTraceSite,
    QueryView, StepName,
};
use crate::remapping::service::{remap_call_with_inputs, remap_select};
use crate::remapping::types::ParameterCheck;
use crate::rooting::service::{
    RootAttribution, check_declared_step_conflicts, rewrite_call_declared_arguments,
    rewrite_select_declared_sources,
};
use crate::syntax::errors::SyntaxError;
use crate::syntax::interface::Syntax;
use crate::syntax::types::RyoQlQuery;
use crate::validation::errors::{ValidationError, attributed};
use crate::validation::service::{
    DeclaredRelationStatus, OutputValidation, check_call_step_argument, check_conditions,
    check_declared_relation, check_required_arguments, check_step_reference, check_value,
    resolve_parameters, validation_error,
};
use crate::validation::types::Known;
use instrumentation::{Instruments, PointName};
use ryo_operators::{OperatorCatalog, OperatorLookup, OperatorName};
use ryo_relations::{Catalog, HostedRelation, RelationLookup, RelationName};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The concrete services supplied by the construction edge.
pub trait CheckEnv: Send + Sync {
    /// Source reader.
    type Syntax: Syntax;
    /// Relation descriptors.
    type Catalog: Catalog + Send + Sync;
    /// Operator descriptors.
    type Operators: OperatorCatalog + Send + Sync;
    /// Instruments covering this check.
    type Instruments: Instruments;
}

/// Checks a request with collaborators retained at construction.
#[derive(Debug)]
pub struct CheckService<E: CheckEnv> {
    /// Reader supplied at composition.
    syntax: E::Syntax,
    /// Declared relation vocabulary.
    catalog: E::Catalog,
    /// Operator vocabulary and argument roles.
    operators: E::Operators,
    /// Recorder supplied when constructing this service.
    instruments: E::Instruments,
}

impl<E: CheckEnv> CheckService<E> {
    /// Bind all dependencies of the checker.
    #[must_use = "use the constructed checker to validate the request"]
    pub const fn new(
        syntax: E::Syntax,
        catalog: E::Catalog,
        operators: E::Operators,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            syntax,
            catalog,
            operators,
            instruments,
        }
    }

    /// Resolve the operation shape of a written operator call name via `&self.operators`.
    fn shape_named(&self, name: &OperationName) -> Option<&'static OperationShape> {
        let OperatorLookup::Named(operator) = self.operators.find(spelling(name).into()) else {
            return None;
        };
        shape_for(operator)
    }

    /// Resolve a written relation name against `&self.catalog` or declared named schemas.
    fn record_relation(
        &self,
        relations: &mut Vec<RelationName>,
        named: &[crate::check::types::NamedRelationSchema],
        written: QueryView<'_>,
    ) {
        let resolved = match self.catalog.relation_named(<&str>::from(written).into()) {
            RelationLookup::Found(relation) => {
                RelationName::from(<&str>::from(self.catalog.name(relation)).to_owned())
            }
            RelationLookup::NotARelation => {
                let written_str = <&str>::from(written);
                let Some(schema) = named
                    .iter()
                    .find(|entry| entry.name.as_ref() == written_str)
                else {
                    return;
                };
                schema.name.clone()
            }
        };
        record_unique_relation(relations, resolved);
    }

    /// Collect all catalog or named relations read by `program` in first-use order.
    fn relations_read(
        &self,
        named: &[crate::check::types::NamedRelationSchema],
        program: &WrittenProgram,
    ) -> Vec<RelationName> {
        let mut relations = Vec::new();
        for step in &program.steps {
            match &step.expression {
                Expression::Select(select) => {
                    if let SourceReference::Relation(text) = &select.from.reference {
                        self.record_relation(&mut relations, named, spelling(text).into());
                    }
                    if let Joining::Joined(join) = &select.join
                        && let SourceReference::Relation(text) = &join.source.reference
                    {
                        self.record_relation(&mut relations, named, spelling(text).into());
                    }
                }
                Expression::Call(call) => {
                    let inputs = self
                        .shape_named(&call.name)
                        .map_or(&[][..], |shape| shape.inputs);
                    for argument in &call.arguments {
                        if let (ArgumentRole::Input, ArgumentValue::Text(text)) =
                            (is_input(inputs, &argument.name), &argument.value)
                        {
                            self.record_relation(&mut relations, named, spelling(text).into());
                        }
                    }
                }
            }
        }
        relations
    }

    /// Collect all operators used by `program` in first-use order.
    fn operators_used(&self, program: &WrittenProgram) -> Vec<OperatorName> {
        let mut used = Vec::new();
        for step in &program.steps {
            let operator = match &step.expression {
                Expression::Select(select) if matches!(select.join, Joining::Joined(_)) => {
                    Some(OperatorName::Join)
                }
                Expression::Select(_) => Some(OperatorName::Select),
                Expression::Call(call) => match self.operators.find(spelling(&call.name).into()) {
                    OperatorLookup::Named(name) => Some(name),
                    OperatorLookup::Unknown => None,
                },
            };
            if let Some(operator) = operator
                && !used.contains(&operator)
            {
                used.push(operator);
            }
        }
        used
    }

    /// Validate bound observation inputs against local duplicates, hosted/named names, and `&self.catalog`.
    fn validate_inputs(
        &self,
        named: &[crate::check::types::NamedRelationSchema],
        hosted: &[HostedRelation],
        inputs: &[BoundObservationInput],
    ) -> Result<(), ObservationInputsError> {
        let mut seen_bindings = BTreeSet::new();
        for input in inputs {
            let name = spelling(&input.name);
            if matches!(
                self.catalog.relation_named(name.into()),
                RelationLookup::Found(_)
            ) {
                return Err(ObservationInputsError::SourceCollision {
                    name: input.name.clone(),
                });
            }
            LocalInputs::new(&self.instruments).validate_local_input(
                &mut seen_bindings,
                named,
                hosted,
                input,
            )?;
        }
        Ok(())
    }

    /// Bind declared external observation inputs in root steps without shadowing local steps.
    fn bind_declared_sources(
        &self,
        root: &mut WrittenProgram,
        observations: &[BoundObservationInput],
        imports: &ImportIndex,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        source: &QuerySourceId,
    ) -> Result<(), LinkingError> {
        let names: BTreeSet<_> = observations.iter().map(|input| &input.name).collect();
        if names.is_empty() {
            return Ok(());
        }
        check_declared_step_conflicts(root, &names, source)?;
        for step in &mut root.steps {
            match &mut step.expression {
                Expression::Select(select) => rewrite_select_declared_sources(select, &names),
                Expression::Call(call) => {
                    let shape = self.shape_named(&call.name);
                    let fragment = imports
                        .0
                        .get(spelling(&call.name))
                        .map(|import| source_id(source, import))
                        .transpose()?
                        .and_then(|id| fragments.get(&id));
                    rewrite_call_declared_arguments(call, shape, fragment, &names);
                }
            }
        }
        Ok(())
    }

    /// Rewrite one fragment step's local identities, inputs, parameters, and nested calls.
    fn remap_step(
        &self,
        step: &mut LetStep,
        context: &RemapContext<'_>,
    ) -> Result<(), LinkingError> {
        let BoundArguments { inputs, parameters } = context.bindings;
        if let Some(identity) = identity_of(step.name.1) {
            step.name.1 = identified(context.identities.get(&identity).copied());
        }
        match &mut step.expression {
            Expression::Select(select) => {
                remap_select(
                    select,
                    context.identities,
                    inputs,
                    parameters,
                    context.source,
                    context.trace,
                )?;
            }
            Expression::Call(call) => {
                self.remap_call(
                    call,
                    context.bindings,
                    context.preceding,
                    context.source,
                    context.trace,
                    ParameterCheck::Strict,
                )?;
            }
        }
        Ok(())
    }

    /// Substitute fragment arguments and resolve relation inputs for one call site.
    fn remap_call(
        &self,
        call: &mut Call,
        bindings: &BoundArguments,
        preceding: &[StepName],
        source: &QuerySourceId,
        trace: &[QueryTraceSite],
        strictness: ParameterCheck,
    ) -> Result<(), LinkingError> {
        let input_slots = self
            .shape_named(&call.name)
            .map_or(&[][..], |shape| shape.inputs);
        remap_call_with_inputs(
            input_slots,
            call,
            bindings,
            preceding,
            source,
            trace,
            strictness,
        )
    }

    /// Link a root query with its parsed fragments and bound observation inputs.
    fn link_with_observations(
        &self,
        bundle: &RyoQlQuery,
        root: WrittenProgram,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        observations: &[BoundObservationInput],
    ) -> Result<WrittenProgram, LinkingError> {
        let checks = FragmentChecker::new(&self.instruments).fragments_checked(bundle, fragments);
        self.link_checked(bundle, root, fragments, observations, &checks)
    }

    /// Link a root query against pre-checked fragments.
    fn link_checked(
        &self,
        bundle: &RyoQlQuery,
        mut root: WrittenProgram,
        fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
        observations: &[BoundObservationInput],
        checks: &FragmentChecks,
    ) -> Result<WrittenProgram, LinkingError> {
        let PreparedRootLink {
            root_id,
            root_imports,
            mut next,
        } = RootLink::new(&self.instruments).prepare_root_link(bundle, &mut root, checks)?;
        let mut linked = Vec::new();
        let mut root_visible = Vec::new();
        let mut contracts = Vec::new();
        self.bind_declared_sources(&mut root, observations, &root_imports, fragments, &root_id)?;
        let mut expansion = ExpansionState {
            fragments,
            imports: &checks.imports,
            root_parameters: &root.parameters,
            next: &mut next,
            origins: &mut root.origins,
            step_origins: &mut root.step_origins,
            contracts: &mut contracts,
        };
        let unbound = BoundArguments::default();
        for original in root.steps.clone() {
            if let Expression::Call(call) = &original.expression
                && let Some(import) = root_imports.0.get(spelling(&call.name))
            {
                let target = source_id(&root_id, import)?;
                let trace: Arc<[QueryTraceSite]> = Arc::new([
                    trace_site(&root_id, &target, import.span),
                    trace_site(&root_id, &target, call.span),
                ]);
                let expanded = self.expand_fragment(
                    &mut expansion,
                    &FragmentInvocation {
                        source: &target,
                        call,
                        result_name: &original.name,
                        preceding: &root_visible,
                        inherited: &unbound,
                        trace: &trace,
                    },
                )?;
                linked.extend(expanded);
            } else {
                let mut remapped_step = original.clone();
                if let Expression::Call(call) = &mut remapped_step.expression {
                    self.remap_call(
                        call,
                        &unbound,
                        &root_visible,
                        &root_id,
                        &[],
                        ParameterCheck::Lenient,
                    )?;
                }
                linked.push(remapped_step);
            }
            root_visible.push(original.name);
        }
        root.linked = Linking::Linked;
        root.steps = linked;
        root.fragment_contracts = contracts;
        RootAttribution::new(&self.instruments).attribute_root(&mut root, &root_id);
        Ok(root)
    }

    /// Expand one fragment call with its source-local bindings and trace.
    fn expand_fragment(
        &self,
        state: &mut ExpansionState<'_>,
        invocation: &FragmentInvocation<'_>,
    ) -> Result<Vec<LetStep>, LinkingError> {
        let FragmentInvocation {
            source,
            call,
            result_name,
            preceding,
            inherited,
            trace,
        } = *invocation;
        let fragment = state.fragments.get(source).ok_or_else(|| {
            located(
                source,
                call.span,
                trace,
                format!(
                    "query module `{}` was not parsed",
                    <&str>::from(crate::syntax::service::query_source_id_text(source))
                ),
            )
        })?;
        let bound = bind_arguments(
            source,
            fragment,
            call,
            preceding,
            inherited,
            state.root_parameters,
            trace,
        )?;
        let step_identities =
            identities(fragment, source, result_name, trace, state.next, call.span)?;
        let mut expanded = Vec::new();
        let mut visible = Vec::new();
        for original in &fragment.steps {
            let mut step = original.clone();
            let context = RemapContext {
                identities: &step_identities,
                bindings: &bound,
                source,
                preceding: &visible,
                trace,
            };
            self.remap_step(&mut step, &context)?;
            if identity_of(step.name.1) == identity_of(result_name.1) {
                step.name.0 = result_name.0.clone();
            }
            let step_origin = QueryOrigin {
                source_id: source.clone(),
                span: step.span,
                trace: shared_trace(Arc::clone(trace)),
            };
            state.origins.push(step_origin.clone());
            if let Some(identity) = identity_of(step.name.1) {
                let _previous_step_origin = state.step_origins.insert(identity, step_origin);
            }
            let seen = identified(identity_of(step.name.1));
            if let Expression::Call(inner) = &step.expression
                && let Some(import) = state
                    .imports
                    .get(source)
                    .and_then(|found| found.0.get(spelling(&inner.name)))
            {
                let target = source_id(source, import)?;
                let step_trace: Arc<[QueryTraceSite]> = trace
                    .iter()
                    .cloned()
                    .chain([
                        trace_site(source, &target, import.span),
                        trace_site(source, &target, inner.span),
                    ])
                    .collect();
                expanded.extend(self.expand_fragment(
                    state,
                    &FragmentInvocation {
                        source: &target,
                        call: inner,
                        result_name: &step.name,
                        preceding: &visible,
                        inherited: &bound,
                        trace: &step_trace,
                    },
                )?);
            } else {
                expanded.push(step);
            }
            visible.push(StepName(original.name.0.clone(), seen));
        }
        state.contracts.push(contract(
            fragment,
            source,
            result_name,
            trace,
            &expanded,
            &bound.inputs,
        )?);
        Ok(expanded)
    }

    /// Validate that every relation, step, operator, and parameter in `program` exists.
    fn validate_with_observations(
        &self,
        program: &WrittenProgram,
        hosted: &[HostedRelation],
        named: &[crate::check::types::NamedRelationSchema],
        root_span: QuerySpan,
        observations: &[BoundObservationInput],
    ) -> Result<(), ValidationError> {
        crate::checking::service::validate_identities(program)?;
        let mut known = Known {
            linking: program.linked,
            steps: Vec::new(),
            hosted,
            named,
            span: root_span,
            observations,
        };
        for step in &program.steps {
            if program.linked == Linking::Unlinked
                && known.steps.iter().any(|existing| existing.0 == step.name.0)
            {
                return Err(ValidationError::DuplicateStep {
                    name: step.name.0.clone(),
                    span: step.span,
                });
            }
            let checked = match &step.expression {
                Expression::Select(select) => {
                    self.check_select(select, &known, &program.parameters)
                }
                Expression::Call(call) => self.check_call(call, &known, &program.parameters),
            };
            checked.map_err(|error| {
                if matches!(error, ValidationError::IncompatibleNamed { .. }) {
                    return error;
                }
                attributed(
                    error,
                    identity_of(step.name.1)
                        .and_then(|identity| program.step_origins.get(&identity)),
                )
            })?;
            known.steps.push(&step.name);
        }
        OutputValidation::new(&self.instruments).check_program_outputs(program, &known)
    }

    /// Validate a `select` step's sources, join columns, and filter parameters.
    fn check_select(
        &self,
        select: &Select,
        known: &Known<'_>,
        parameters: &[ParameterDeclaration],
    ) -> Result<(), ValidationError> {
        self.check_source(&select.from, known)?;
        if let Joining::Joined(join) = &select.join {
            self.check_source(&join.source, known)?;
            if select.columns == Columns::Every {
                return Err(ValidationError::JoinNeedsColumns {
                    span: select.from.span,
                });
            }
        }
        check_conditions(&select.filters, parameters)
    }

    /// Validate that a `select` source names a known relation or earlier step.
    fn check_source(&self, source: &QuerySource, known: &Known<'_>) -> Result<(), ValidationError> {
        match &source.reference {
            SourceReference::Relation(text) => {
                self.check_relation(QueryView::from(spelling(text)), source.span, known)
            }
            SourceReference::Step(text) => check_step_reference(text, source.span, known),
        }
    }

    /// Validate that `text` names a declared relation or a catalog relation.
    fn check_relation(
        &self,
        text: QueryView<'_>,
        span: QuerySpan,
        known: &Known<'_>,
    ) -> Result<(), ValidationError> {
        if check_declared_relation(text, known)? == DeclaredRelationStatus::Declared {
            return Ok(());
        }
        match self.catalog.relation_named(<&str>::from(text).into()) {
            RelationLookup::Found(_) => Ok(()),
            RelationLookup::NotARelation => Err(ValidationError::UnknownRelation {
                name: <&str>::from(text).to_owned().into(),
                span,
            }),
        }
    }

    /// Validate an operator call's name, required arguments, parameter references, and relation inputs.
    fn check_call(
        &self,
        call: &Call,
        known: &Known<'_>,
        parameters: &[ParameterDeclaration],
    ) -> Result<(), ValidationError> {
        let Some(shape) = self.shape_named(&call.name) else {
            return Err(ValidationError::UnknownOperation {
                name: call.name.clone(),
                span: call.span,
            });
        };
        check_required_arguments(call, shape)?;
        for argument in &call.arguments {
            check_value(&argument.value, parameters, call)?;
            if is_input(shape.inputs, &argument.name) == ArgumentRole::Input {
                if let ArgumentValue::Text(text) = &argument.value {
                    self.check_relation(QueryView::from(spelling(text)), call.span, known)?;
                } else {
                    check_call_step_argument(&argument.value, call.span, known)?;
                }
            }
        }
        Ok(())
    }

    /// Link the retained source and validate the resulting declarations.
    fn finish(
        &self,
        request: QueryRequest,
        root: WrittenProgram,
        modules: ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        let linking = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckLink));
        let linked = self.link_with_observations(
            &request.text,
            root.clone(),
            crate::parse::service::fragments(&modules),
            &request.observations,
        );
        self.instruments.leave(linking, &[]);
        let linked =
            linked.map_err(
                |LinkingError::Located { origin, message }| CheckError::Located {
                    error: Box::new(CheckError::Invalid {
                        span: origin.span,
                        message,
                    }),
                    origin,
                },
            )?;
        let checking_inputs = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckInputs));
        let inputs = self.validate_inputs(&request.named, &request.hosted, &request.observations);
        self.instruments.leave(checking_inputs, &[]);
        inputs.map_err(|why| CheckError::ObservationInputs {
            message: why.to_string().into(),
        })?;
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckValidate));
        let result = self
            .validate_with_observations(
                &linked,
                &request.hosted,
                &request.named,
                QuerySpan {
                    start: 0.into(),
                    end: <&str>::from(crate::syntax::service::root(&request.text))
                        .len()
                        .into(),
                },
                &request.observations,
            )
            .map_err(validation_error)
            .and_then(|()| resolve_parameters(&linked.parameters));
        self.instruments.leave(start, &[]);
        Ok(CheckedQuery {
            source: crate::syntax::service::root_id(&request.text).clone(),
            root,
            modules,
            linked,
            parameters: result?,
            observations: request.observations,
            hosted: request.hosted,
            named: request.named,
        })
    }
}

/// Preserve byte ranges and original source identity from the reader.
fn syntax_error(value: SyntaxError) -> CheckError {
    match value {
        SyntaxError::Unreadable { span, message } => CheckError::Syntax { span, message },
        SyntaxError::Located { origin, message } => CheckError::Located {
            error: Box::new(CheckError::Syntax {
                span: origin.span,
                message,
            }),
            origin,
        },
    }
}

impl<E: CheckEnv> Check for CheckService<E> {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        let point = PointName::from(RyoqlPoint::Check);
        let start = self.instruments.enter(point);
        let result = self
            .syntax
            .read_bundle(&request.text)
            .map_err(syntax_error)
            .and_then(|bundle| self.finish(request, bundle.root, bundle.fragments.into()));
        self.instruments.outcome(
            point,
            if result.is_ok() {
                RyoqlOutcome::Accepted.into()
            } else {
                RyoqlOutcome::Refused.into()
            },
        );
        self.instruments.leave(start, &[]);
        result
    }

    fn check_parsed(
        &self,
        request: QueryRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        let point = PointName::from(RyoqlPoint::CheckParsed);
        let start = self.instruments.enter(point);
        let result = self
            .syntax
            .read_root(&request.text)
            .map_err(syntax_error)
            .and_then(|root| self.finish(request, root, modules.clone()));
        self.instruments.outcome(
            point,
            if result.is_ok() {
                RyoqlOutcome::Accepted.into()
            } else {
                RyoqlOutcome::Refused.into()
            },
        );
        self.instruments.leave(start, &[]);
        result
    }

    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        ConditionSites::new(&self.instruments).located(&query.linked, word)
    }

    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckSummary));
        let result = QuerySummary {
            relations: self.relations_read(&query.named, &query.linked),
            operators: self.operators_used(&query.linked),
        };
        self.instruments.leave(start, &[]);
        result
    }
}

/// Borrow the name of an input binding.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn observation_binding_name_text(name: &ObservationBindingName) -> QueryView<'_> {
    spelling(name).into()
}

/// Borrow the name of a written observation.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn observation_name_text(name: &ObservationName) -> QueryView<'_> {
    spelling(name).into()
}
