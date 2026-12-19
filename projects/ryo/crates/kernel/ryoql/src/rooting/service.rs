//! The `rooting` service: free functions named by verb over the identities and origins the root of a bundle is given.
use super::interface::RootingServicePort;
use crate::check::types::BoundObservationInput;
use crate::check::types::ObservationBindingName;
use crate::checking::types::ImportIndex;
use crate::linking::errors::LinkingError;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::operation_shapes::types::ArgumentRole;
use crate::operation_shapes::types::OperationShape;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenRelation;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorLookup;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Attribute root expressions without replacing fragment origins.
#[derive(Debug)]
pub(super) struct RootingService<O, I> {
    /// Instruments supplied by the checker.
    /// Selected by the caller.
    operators: O,
    /// Record calls for the selected instrumentation kit.
    instruments: I,
}
impl<O: OperatorCatalogServicePort + Send + Sync, I: Instruments> RootingService<O, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(operators: O, instruments: I) -> Self {
        Self {
            operators,
            instruments,
        }
    }
}
impl<O: OperatorCatalogServicePort + Send + Sync, I: Instruments> RootingServicePort
    for RootingService<O, I>
{
    /// Assigns root source locations to parser nodes not already attributed to fragments.
    fn attribute_root(&self, program: &mut WrittenProgram, root: &QuerySourceId) {
        let point = concat!(module_path!(), stringify!(::attribute_root)).into();
        self.instruments.measure(point, || {
            for import in &program.imports {
                program.origins.push(QueryOrigin {
                    source_id: root.clone(),
                    span: import.span,
                    trace: QueryTrace::default(),
                });
            }
            for step in &program.steps {
                if let StepIdentified::Assigned(identity) = step.name.1 {
                    let _root_step_origin =
                        program
                            .step_origins
                            .entry(identity)
                            .or_insert_with(|| QueryOrigin {
                                source_id: root.clone(),
                                span: step.span,
                                trace: QueryTrace::default(),
                            });
                }
                program.origins.push(QueryOrigin {
                    source_id: root.clone(),
                    span: step.span,
                    trace: QueryTrace::default(),
                });
                if let Expression::Call(call) = &step.expression {
                    program.origins.push(QueryOrigin {
                        source_id: root.clone(),
                        span: call.span,
                        trace: QueryTrace::default(),
                    });
                }
            }
            program.origins.push(QueryOrigin {
                source_id: root.clone(),
                span: program.emit.span,
                trace: QueryTrace::default(),
            });
            for output in &mut program.observations {
                let origin = QueryOrigin {
                    source_id: root.clone(),
                    span: output.span,
                    trace: QueryTrace::default(),
                };
                output.origin = Attribution::Located(origin.clone());
                program.origins.push(origin);
            }
            program.emit_origin = Attribution::Located(QueryOrigin {
                source_id: root.clone(),
                span: program.emit.span,
                trace: QueryTrace::default(),
            });
        });
    }

    /// Completes source-local identities for syntax ports that return named, unlinked programs.
    fn assign_root_identities(&self, program: &mut WrittenProgram) {
        let mut next = program
            .steps
            .iter()
            .filter_map(|step| Option::<StepIdentity>::from(step.name.1).map(u64::from))
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        for step in &mut program.steps {
            if step.name.1 == StepIdentified::Unassigned {
                step.name.1 = StepIdentified::Assigned(StepIdentity::from(next));
                next = next.saturating_add(1);
            }
        }
        for place in 0..program.steps.len() {
            let (preceding, current) = program.steps.split_at_mut(place);
            if let Some(step) = current.first_mut()
                && let Expression::Select(select) = &mut step.expression
            {
                let sources = std::iter::once(&mut select.from).chain(match &mut select.join {
                    Joining::Alone => None,
                    Joining::Joined(join) => Some(&mut join.source),
                });
                for source in sources {
                    if let SourceReference::Step(reference) = &mut source.reference
                        && reference.1 == StepIdentified::Unassigned
                    {
                        reference.1 = preceding
                            .iter()
                            .rev()
                            .find(|candidate| candidate.name.0 == reference.0)
                            .map_or(StepIdentified::Unassigned, |candidate| candidate.name.1);
                    }
                }
            }
        }
        for output in &mut program.observations {
            if output.step.1 == StepIdentified::Unassigned {
                output.step.1 = program
                    .steps
                    .iter()
                    .rev()
                    .find(|step| step.name.0 == output.step.0)
                    .map_or(StepIdentified::Unassigned, |step| step.name.1);
            }
        }
        if program.emit.step.1 == StepIdentified::Unassigned {
            program.emit.step.1 = program
                .steps
                .iter()
                .rev()
                .find(|step| step.name.0 == program.emit.step.0)
                .map_or(StepIdentified::Unassigned, |step| step.name.1);
        }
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
        for import in imports.0.values() {
            let _target = import.target.as_ref().map_err(Clone::clone)?;
        }
        for step in &mut root.steps {
            match &mut step.expression {
                Expression::Select(select) => {
                    rewrite_select_declared_sources(select, &names);
                }
                Expression::Call(call) => {
                    let shape = match self.operators.find(call.name.as_ref().into()) {
                        OperatorLookup::Named(operator) => {
                            crate::operation_shapes::constants::shape_for(operator)
                        }
                        OperatorLookup::Unknown => None,
                    };
                    let fragment = imports
                        .0
                        .get(call.name.as_ref())
                        .map(|import| import.target.as_ref().map_err(Clone::clone))
                        .transpose()?
                        .and_then(|id| fragments.get(id));
                    rewrite_call_declared_arguments(call, shape, fragment, &names);
                }
            }
        }
        Ok(())
    }
}
/// Reject any root step whose name conflicts with a declared observation input.
fn check_declared_step_conflicts(
    root: &WrittenProgram,
    names: &BTreeSet<&ObservationBindingName>,
    source: &QuerySourceId,
) -> Result<(), LinkingError> {
    for step in &root.steps {
        let step_name = step.name.0.as_ref();
        if names.iter().any(|declared| declared.as_ref() == step_name) {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: step.span,
                trace: &[],
                message: format!(
                    "step `{}` conflicts with a declared observation input",
                    step.name.0
                ),
            })
            .0);
        }
    }
    Ok(())
}

/// Rewrite unqualified observation-input step references in a select into explicit relations.
fn rewrite_select_declared_sources(select: &mut Select, names: &BTreeSet<&ObservationBindingName>) {
    let joined = match &mut select.join {
        Joining::Alone => None,
        Joining::Joined(join) => Some(&mut join.source),
    };
    for input in std::iter::once(&mut select.from).chain(joined) {
        if let SourceReference::Step(name) = &input.reference
            && name.1 == StepIdentified::Unassigned
            && names
                .iter()
                .any(|declared| declared.as_ref() == name.0.as_ref())
        {
            input.reference = SourceReference::Relation(WrittenRelation(name.0.as_ref().into()));
        }
    }
}

/// Rewrite relation-input arguments of a call referencing declared observation inputs.
fn rewrite_call_declared_arguments(
    call: &mut Call,
    shape: Option<&OperationShape>,
    fragment: Option<&FragmentProgram>,
    names: &BTreeSet<&ObservationBindingName>,
) {
    for argument in &mut call.arguments {
        let relation_input = shape.is_some_and(|shape| {
            crate::operation_shapes::constants::is_input(shape.inputs, &argument.name)
                == ArgumentRole::Input
        }) || fragment.is_some_and(|fragment| {
            fragment
                .inputs
                .iter()
                .any(|input| input.name.as_ref() == argument.name.as_ref())
        });
        if !relation_input {
            continue;
        }
        let external = match &argument.value {
            ArgumentValue::Word(name)
                if names
                    .iter()
                    .any(|declared| declared.as_ref() == name.as_ref()) =>
            {
                Some(name.as_ref().into())
            }
            ArgumentValue::Step(name)
                if name.1 == StepIdentified::Unassigned
                    && names
                        .iter()
                        .any(|declared| declared.as_ref() == name.0.as_ref()) =>
            {
                Some(name.0.as_ref().into())
            }
            ArgumentValue::Word(_)
            | ArgumentValue::Step(_)
            | ArgumentValue::Text(_)
            | ArgumentValue::Number(_)
            | ArgumentValue::Parameter(_)
            | ArgumentValue::List(_)
            | ArgumentValue::Map(_) => None,
        };
        if let Some(name) = external {
            argument.value = ArgumentValue::Text(WrittenLiteral(name));
        }
    }
}
