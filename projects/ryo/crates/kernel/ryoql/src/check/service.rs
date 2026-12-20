//! Front checks composed with the caller's syntax, relation catalog, operator catalog and instruments.
use super::errors::CheckError;
use super::interface::CheckServicePort;
use crate::check::types::BoundObservationInput;
use crate::check::types::CheckedQuery;
use crate::check::types::NamedRelationSchema;
use crate::check::types::QueryRequest;
use crate::check::types::QuerySummary;
use crate::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
use crate::checking::interface::CheckingServicePort;
use crate::checking::types::ImportGraph;
use crate::expanding::interface::ExpandingServicePort;
use crate::expanding::types::ExpansionState;
use crate::expanding::types::FragmentInvocation;
use crate::expanding::types::PreparedRootLink;
use crate::expanding::types::RemapContext;
use crate::fragment_binding::interface::FragmentBindingServicePort;
use crate::fragment_binding::types::BoundArguments;
use crate::fragment_binding::types::CallSite;
use crate::kind_conditions::interface::KindConditionsServicePort;
use crate::linking::errors::{LinkFault, LinkingError};
use crate::linking::interface::LinkingServicePort;
use crate::linking::types::ImportTarget;
use crate::linking::types::LinkedCall;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::observation_inputs::errors::ObservationInputsError;
use crate::observation_inputs::interface::ObservationInputsServicePort;
use crate::observation_inputs::types::SeenObservationBindings;
use crate::operation_shapes::constants as operation_shapes;
use crate::operation_shapes::interface::OperationShapesServicePort;
use crate::operation_shapes::types::ArgumentRole;
use crate::operation_shapes::types::OperationShape;
use crate::parse::types::ParsedModules;
use crate::parse::types::RyoqlOutcome;
use crate::parse::types::RyoqlPoint;
use crate::program::types::FragmentPrograms;
use crate::program::types::ImportDeclaration;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::OperationName;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::{QuerySourceId, QuerySpan};
use crate::remapping::interface::RemappingServicePort;
use crate::remapping::types::ParameterCheck;
use crate::rooting::interface::RootingServicePort;
use crate::ryo_ql_syntax::errors::SyntaxError;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use crate::validation::interface::ValidationServicePort;
use instrumentation::Instruments;
use instrumentation::PointName;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;
use std::sync::Arc;

/// Retains the dependencies selected by the caller.
#[derive(Debug)]
pub(super) struct CheckService<S, C, O, T, V, A, B, D, F, G, L, M, R, I> {
    /// Read root and fragment documents.
    syntax: S,
    /// Resolve built-in relation descriptions.
    catalog: C,
    /// Look up registered operations.
    operators: O,
    /// Locate bound comparison sites.
    conditions: T,
    /// Validate observation inputs.
    inputs: V,
    /// Check references and argument types.
    validation: A,
    /// Bind fragment arguments to parameters.
    binding: B,
    /// Check fragment names and imports.
    checking: D,
    /// Expand hygienic fragment calls.
    expanding: F,
    /// Resolve module targets and traces.
    linking: G,
    /// Inspect operator input and output shapes.
    operation_shapes: L,
    /// Rewrite references after expansion.
    remapping: M,
    /// Attribute the root and assign identities.
    rooting: R,
    /// Record calls for the selected instrumentation kit.
    instruments: I,
}
impl<
    S: RyoQlSyntaxServicePort,
    C: CatalogServicePort + Send + Sync,
    O: OperatorCatalogServicePort + Send + Sync,
    T: KindConditionsServicePort,
    V: ObservationInputsServicePort,
    A: ValidationServicePort,
    B: FragmentBindingServicePort,
    D: CheckingServicePort,
    F: ExpandingServicePort,
    G: LinkingServicePort,
    L: OperationShapesServicePort,
    M: RemappingServicePort,
    R: RootingServicePort,
    I: Instruments,
> CheckService<S, C, O, T, V, A, B, D, F, G, L, M, R, I>
{
    /// Retain the selected dependencies for subsequent requests.
    pub(super) fn new(
        syntax: S,
        catalogs: CheckCatalogs<C, O, L>,
        checks: InputChecks<T, V, A>,
        modules: ModuleChecks<D, F, G, R>,
        calls: CallBinding<B, M>,
        instruments: I,
    ) -> Self {
        let CheckCatalogs {
            catalog,
            operators,
            operation_shapes,
        } = catalogs;
        let InputChecks {
            conditions,
            inputs,
            validation,
        } = checks;
        let ModuleChecks {
            checking,
            expanding,
            linking,
            rooting,
        } = modules;
        let CallBinding { binding, remapping } = calls;
        Self {
            syntax,
            catalog,
            operators,
            conditions,
            inputs,
            validation,
            binding,
            checking,
            expanding,
            linking,
            operation_shapes,
            remapping,
            rooting,
            instruments,
        }
    }
    /// Resolve the operation shape of a written operator call name via `&self.operators`.
    fn shape_named(&self, name: &OperationName) -> Option<&'static OperationShape> {
        let OperatorLookup::Named(operator) = self.operators.find(name.as_ref().into()) else {
            return None;
        };
        operation_shapes::shape_for(operator)
    }

    /// Resolve a written relation name against `&self.catalog` or declared named schemas.
    fn record_relation(
        &self,
        relations: &mut Vec<RelationName>,
        named: &[NamedRelationSchema],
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
        named: &[NamedRelationSchema],
        program: &WrittenProgram,
    ) -> Vec<RelationName> {
        let mut relations = Vec::new();
        for step in &program.steps {
            match &step.expression {
                Expression::Select(select) => {
                    if let SourceReference::Relation(text) = &select.from.reference {
                        self.record_relation(&mut relations, named, text.as_ref().into());
                    }
                    if let Joining::Joined(join) = &select.join
                        && let SourceReference::Relation(text) = &join.source.reference
                    {
                        self.record_relation(&mut relations, named, text.as_ref().into());
                    }
                }
                Expression::Call(call) => {
                    let inputs = self
                        .shape_named(&call.name)
                        .map_or(&[][..], |shape| shape.inputs);
                    for argument in &call.arguments {
                        if let (ArgumentRole::Input, ArgumentValue::Text(text)) = (
                            operation_shapes::is_input(inputs, &argument.name),
                            &argument.value,
                        ) {
                            self.record_relation(&mut relations, named, text.as_ref().into());
                        }
                    }
                }
            }
        }
        relations
    }

    /// Validate bound observation inputs against local duplicates, hosted/named names, and `&self.catalog`.
    fn validate_inputs(
        &self,
        named: &[NamedRelationSchema],
        hosted: &[HostedRelation],
        inputs: &[BoundObservationInput],
    ) -> Result<(), ObservationInputsError> {
        let mut seen_bindings = SeenObservationBindings::default();
        for input in inputs {
            let name = input.name.as_ref();
            if matches!(
                self.catalog.relation_named(name.into()),
                RelationLookup::Found(_)
            ) {
                return Err(ObservationInputsError::SourceCollision {
                    name: input.name.clone(),
                });
            }
            self.inputs
                .validate_local_input(&mut seen_bindings, named, hosted, input)?;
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
        if let StepIdentified::Assigned(identity) = step.name.1 {
            step.name.1 = context
                .identities
                .0
                .get(&identity)
                .copied()
                .map_or(StepIdentified::Unassigned, StepIdentified::Assigned);
        }
        match &mut step.expression {
            Expression::Select(select) => {
                self.remapping.remap_select(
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
        self.binding.remap_call_with_inputs(
            input_slots,
            call,
            bindings,
            preceding,
            CallSite { source, trace },
            strictness,
        )
    }

    /// Resolve targets once while retaining any diagnostic until declarations are validated.
    fn imports_for(
        &self,
        source: &QuerySourceId,
        imports: &[ImportDeclaration],
    ) -> Vec<ImportTarget> {
        imports
            .iter()
            .map(|import| self.linking.resolve_import(source, import))
            .collect()
    }

    /// Expansion must follow the same edge whose target and cycles were checked.
    fn link_checked_call(
        &self,
        source: &QuerySourceId,
        import: &ImportTarget,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError> {
        let target = import.target.as_ref().map_err(Clone::clone)?;
        let linked = self.linking.link_call(source, import, span, parents)?;
        if linked.target != *target {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span,
                trace: parents,
                message: LinkFault::ChangedTarget,
            })
            .0);
        }
        Ok(linked)
    }

    /// Link a root query with its parsed fragments and bound observation inputs.
    fn link_with_observations(
        &self,
        bundle: &RyoQlQuery,
        mut root: WrittenProgram,
        fragments: &FragmentPrograms,
        observations: &[BoundObservationInput],
    ) -> Result<WrittenProgram, LinkingError> {
        self.rooting.assign_root_identities(&mut root);
        let graph = ImportGraph {
            root: self.imports_for(&bundle.root.id, &root.imports),
            fragments: fragments
                .0
                .iter()
                .filter(|(_, fragment)| !fragment.imports.is_empty())
                .map(|(id, fragment)| (id.clone(), self.imports_for(id, &fragment.imports)))
                .collect(),
        };
        let checks = self
            .checking
            .fragments_checked(bundle, &root, fragments, graph);
        let PreparedRootLink {
            root_id,
            root_imports,
            fragment_imports,
            mut next,
        } = self.expanding.prepare_root_link(bundle, &root, checks)?;
        let mut linked = Vec::new();
        let mut root_visible = Vec::new();
        let mut contracts = Vec::new();
        self.rooting.bind_declared_sources(
            &mut root,
            observations,
            &root_imports,
            fragments,
            &root_id,
        )?;
        let mut expansion = ExpansionState {
            fragments,
            imports: &fragment_imports,
            root_parameters: &root.parameters,
            next: &mut next,
            origins: &mut root.origins,
            step_origins: &mut root.step_origins,
            contracts: &mut contracts,
        };
        let unbound = BoundArguments::default();
        for original in root.steps.clone() {
            if let Expression::Call(call) = &original.expression
                && let Some(import) = root_imports.0.get(call.name.as_ref())
            {
                let LinkedCall { target, trace } =
                    self.link_checked_call(&root_id, import, call.span, &[])?;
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
        self.rooting.attribute_root(&mut root, &root_id);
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
        let fragment = state.fragments.0.get(source).ok_or_else(|| {
            LinkFailure::from(LinkRefusal {
                source_id: source,
                span: call.span,
                trace,
                message: format!("query module `{}` was not parsed", source.as_ref()),
            })
            .0
        })?;
        let bound = self.binding.bind_arguments(
            state.root_parameters,
            CallSite { source, trace },
            fragment,
            call,
            preceding,
            inherited,
        )?;
        let step_identities = self.expanding.identities(
            fragment,
            source,
            result_name,
            trace,
            state.next,
            call.span,
        )?;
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
            if step.name.1 == result_name.1 {
                step.name.0 = result_name.0.clone();
            }
            let step_origin = QueryOrigin {
                source_id: source.clone(),
                span: step.span,
                trace: QueryTrace {
                    sites: Arc::clone(trace),
                },
            };
            state.origins.push(step_origin.clone());
            if let StepIdentified::Assigned(identity) = step.name.1 {
                let _previous_step_origin = state.step_origins.insert(identity, step_origin);
            }
            let seen = step.name.1;
            if let Expression::Call(inner) = &step.expression
                && let Some(import) = state
                    .imports
                    .get(source)
                    .and_then(|found| found.0.get(inner.name.as_ref()))
            {
                let LinkedCall {
                    target,
                    trace: step_trace,
                } = self.link_checked_call(source, import, inner.span, trace)?;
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
        state.contracts.push(self.expanding.contract(
            fragment,
            source,
            result_name,
            &QueryTrace {
                sites: Arc::clone(trace),
            },
            &expanded,
            &bound.inputs,
        )?);
        Ok(expanded)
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
            modules.as_ref(),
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
        let parameters = self.validation.validate(&linked, &request)?.0;
        Ok(CheckedQuery {
            source: request.text.root.id.clone(),
            root,
            modules,
            linked,
            parameters,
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

impl<
    S: RyoQlSyntaxServicePort,
    C: CatalogServicePort + Send + Sync,
    O: OperatorCatalogServicePort + Send + Sync,
    T: KindConditionsServicePort,
    V: ObservationInputsServicePort,
    A: ValidationServicePort,
    B: FragmentBindingServicePort,
    D: CheckingServicePort,
    F: ExpandingServicePort,
    G: LinkingServicePort,
    L: OperationShapesServicePort,
    M: RemappingServicePort,
    R: RootingServicePort,
    I: Instruments,
> CheckServicePort for CheckService<S, C, O, T, V, A, B, D, F, G, L, M, R, I>
{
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
        self.conditions.located(&query.linked, word)
    }

    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::CheckSummary));
        let result = QuerySummary {
            relations: self.relations_read(&query.named, &query.linked),
            operators: self.operation_shapes.operators_used(&query.linked).0,
        };
        self.instruments.leave(start, &[]);
        result
    }
}

/// Keep the first occurrence of each resolved spelling in source order.
fn record_unique_relation(relations: &mut Vec<RelationName>, resolved: RelationName) {
    if !relations
        .iter()
        .any(|seen| seen.as_ref() == resolved.as_ref())
    {
        relations.push(resolved);
    }
}
