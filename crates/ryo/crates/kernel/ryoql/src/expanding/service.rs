//! The `expanding` service: free functions named by verb over the expansion of every imported-fragment call into fresh, identity-linked steps.

use crate::binding::service::bind_arguments;
use crate::binding::types::Bindings;
use crate::binding::types::BoundArguments;
use crate::checking::service::fragments_checked;
use crate::checking::service::imports_for;
use crate::checking::service::reject_root_cycles;
use crate::checking::service::validate_import_targets;
use crate::checking::service::validate_step_names;
use crate::checking::types::FragmentChecks;
use crate::checking::types::ImportIndex;
use crate::linking::errors::LinkingError;
use crate::linking::service::located;
use crate::linking::service::source_id;
use crate::linking::service::trace_site;
use crate::program::service::shared_trace;
use crate::program::types::FragmentContract;
use crate::program::types::FragmentContractInput;
use crate::program::types::FragmentProgram;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::Expression;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::remapping::service::{remap_call, remap_step};
use crate::remapping::types::ParameterCheck;
use crate::rooting::service::{assign_root_identities, attribute_root, bind_declared_sources};
use crate::syntax::types::RyoQlQuery;
use ryo_operators::{OperatorLookup, OperatorWord};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Bind declared external input names before expanding calls; no local definition is synthesized.
pub(crate) fn link_with_observations(
    find_operator: &impl Fn(OperatorWord<'_>) -> OperatorLookup,
    bundle: &RyoQlQuery,
    root: WrittenProgram,
    fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
    observations: &[crate::check::types::BoundObservationInput],
) -> Result<WrittenProgram, LinkingError> {
    let checks = fragments_checked(bundle, fragments);
    link_checked(
        find_operator,
        bundle,
        root,
        fragments,
        observations,
        &checks,
    )
}

/// The link of a root over fragments whose checks were made already (`checking::service::fragments_checked`): what
/// `link_with_observations` answers, the fragments' checks read and not made again. The refusals keep their order: the
/// root's step names and aliases, a fragment's, an import whose module the bundle lacks (the root's or a fragment's,
/// whichever source stands first), a cycle the root reaches, a cycle among the fragments.
pub(crate) fn link_checked(
    find_operator: &impl Fn(OperatorWord<'_>) -> OperatorLookup,
    bundle: &RyoQlQuery,
    mut root: WrittenProgram,
    fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
    observations: &[crate::check::types::BoundObservationInput],
    checks: &FragmentChecks,
) -> Result<WrittenProgram, LinkingError> {
    let root_id = crate::syntax::service::root_id(bundle).clone();
    assign_root_identities(&mut root);
    validate_step_names(&root_id, &root.steps)?;
    let root_imports = imports_for(&root_id, &root.imports)?;
    if let Some(refused) = &checks.refused {
        return Err(refused.clone());
    }
    let own = BTreeMap::from([(root_id.clone(), root_imports.clone())]);
    let own_target = validate_import_targets(bundle, &own);
    match (&checks.target, own_target) {
        (Some(target), Err(_)) if target.source < root_id => return Err(target.error.clone()),
        (_, Err(target_error)) => return Err(target_error),
        (Some(target), Ok(())) => return Err(target.error.clone()),
        (None, Ok(())) => {}
    }
    reject_root_cycles(&root_id, &root_imports, &checks.imports)?;
    if let Some(cycle) = &checks.cycle {
        return Err(cycle.clone());
    }
    let imports = &checks.imports;

    let mut next = StepIdentity::from(
        root.steps
            .iter()
            .filter_map(|step| crate::program::service::identity_of(step.name.1).map(u64::from))
            .max()
            .unwrap_or(0)
            .saturating_add(1),
    );
    let mut linked = Vec::new();
    let mut root_visible = Vec::new();
    let mut contracts = Vec::new();
    bind_declared_sources(
        find_operator,
        &mut root,
        observations,
        &root_imports,
        fragments,
        &root_id,
    )?;
    let mut expansion = Expansion {
        find_operator,
        fragments,
        imports,
        root_parameters: &root.parameters,
        next: &mut next,
        origins: &mut root.origins,
        step_origins: &mut root.step_origins,
        contracts: &mut contracts,
    };
    let unbound = BoundArguments::default();
    for original in root.steps.clone() {
        if let Expression::Call(call) = &original.expression
            && let Some(import) = root_imports
                .0
                .get(crate::program::service::spelling(&call.name))
        {
            let target = source_id(&root_id, import)?;
            // The import and call sites, built once and shared by every origin of the fragment expanded under them.
            let trace: Arc<[QueryTraceSite]> = Arc::new([
                trace_site(&root_id, &target, import.span),
                trace_site(&root_id, &target, call.span),
            ]);
            let expanded = expand(
                &mut expansion,
                &target,
                call,
                &original.name,
                &root_visible,
                &unbound,
                &trace,
            )?;
            linked.extend(expanded);
        } else {
            let mut remapped_step = original.clone();
            if let Expression::Call(call) = &mut remapped_step.expression {
                remap_call(
                    find_operator,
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
    root.linked = crate::query_tokens::types::Linking::Linked;
    root.steps = linked;
    root.fragment_contracts = contracts;
    attribute_root(&mut root, &root_id);
    Ok(root)
}

/// Mutable work and immutable source lookup shared by all expansions of one root.
struct Expansion<'a, F> {
    /// Operator lookup predicate provided by the checker.
    find_operator: &'a F,
    /// Parsed declarations indexed by source.
    fragments: &'a BTreeMap<QuerySourceId, FragmentProgram>,
    /// Import bindings in each document.
    imports: &'a BTreeMap<QuerySourceId, ImportIndex>,
    /// Parameter declarations in the root scope.
    root_parameters: &'a [crate::program::types::ParameterDeclaration],
    /// Next unused hygienic identity.
    next: &'a mut StepIdentity,
    /// Origin in expansion order.
    origins: &'a mut Vec<QueryOrigin>,
    /// Origin by hygienic identity.
    step_origins: &'a mut BTreeMap<StepIdentity, QueryOrigin>,
    /// Collected typed fragment boundaries.
    contracts: &'a mut Vec<FragmentContract>,
}

/// Expand one call with its source-local bindings and trace.
fn expand<F>(
    state: &mut Expansion<'_, F>,
    source: &QuerySourceId,
    call: &Call,
    result_name: &StepName,
    preceding: &[StepName],
    inherited: &BoundArguments,
    trace: &Arc<[QueryTraceSite]>,
) -> Result<Vec<LetStep>, LinkingError>
where
    F: Fn(OperatorWord<'_>) -> OperatorLookup,
{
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
    let identities = identities(fragment, source, result_name, trace, state.next, call.span)?;
    let mut expanded = Vec::new();
    // Keep the fragment's lexical frame separate from flattened expansion output: a nested
    // fragment exposes only its call result, never its private local definitions.
    let mut visible = Vec::new();
    for original in &fragment.steps {
        let mut step = original.clone();
        remap_step(
            state.find_operator,
            &mut step,
            &identities,
            &bound,
            source,
            &visible,
            trace,
        )?;
        if crate::program::service::identity_of(step.name.1)
            == crate::program::service::identity_of(result_name.1)
        {
            step.name.0 = result_name.0.clone();
        }
        let step_origin = QueryOrigin {
            source_id: source.clone(),
            span: step.span,
            trace: shared_trace(Arc::clone(trace)),
        };
        state.origins.push(step_origin.clone());
        if let Some(identity) = crate::program::service::identity_of(step.name.1) {
            let _previous_step_origin = state.step_origins.insert(identity, step_origin);
        }
        let seen =
            crate::program::service::identified(crate::program::service::identity_of(step.name.1));
        if let Expression::Call(inner) = &step.expression
            && let Some(import) = state
                .imports
                .get(source)
                .and_then(|found| found.0.get(crate::program::service::spelling(&inner.name)))
        {
            let target = source_id(source, import)?;
            // This call's sites under the fragment's, built once for every origin expanded under them.
            let step_trace: Arc<[QueryTraceSite]> = trace
                .iter()
                .cloned()
                .chain([
                    trace_site(source, &target, import.span),
                    trace_site(source, &target, inner.span),
                ])
                .collect();
            expanded.extend(expand(
                state,
                &target,
                inner,
                &step.name,
                &visible,
                &bound,
                &step_trace,
            )?);
        } else {
            expanded.push(step);
        }
        // A later step of the fragment sees this one by its written name and its identity in this expansion.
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
/// Replace source-local identities, preserving the result identity visible at the call.
fn identities(
    fragment: &FragmentProgram,
    source: &QuerySourceId,
    result_name: &StepName,
    trace: &[QueryTraceSite],
    next: &mut StepIdentity,
    call_span: crate::syntax::types::QuerySpan,
) -> Result<BTreeMap<StepIdentity, StepIdentity>, LinkingError> {
    use crate::program::service::identity_of;
    let result_identity = identity_of(fragment.result.step.1).ok_or_else(|| {
        located(
            source,
            fragment.result.span,
            trace,
            crate::linking::errors::LinkFault::UndeclaredReturnedStep,
        )
    })?;
    let mut identities = BTreeMap::new();
    for step in &fragment.steps {
        let identity = identity_of(step.name.1).ok_or_else(|| {
            located(
                source,
                step.span,
                trace,
                crate::linking::errors::LinkFault::MissingStepIdentity,
            )
        })?;
        let replacement = if identity == result_identity {
            identity_of(result_name.1).ok_or_else(|| {
                located(
                    source,
                    call_span,
                    trace,
                    crate::linking::errors::LinkFault::MissingCallIdentity,
                )
            })?
        } else {
            let fresh = *next;
            *next = StepIdentity::from(u64::from(*next).saturating_add(1));
            fresh
        };
        let _previous_identity = identities.insert(identity, replacement);
    }

    Ok(identities)
}
/// Save the fragment's input and output contract for the plan consumer.
fn contract(
    fragment: &FragmentProgram,
    source: &QuerySourceId,
    result_name: &StepName,
    trace: &Arc<[QueryTraceSite]>,
    expanded: &[LetStep],
    inputs: &Bindings,
) -> Result<FragmentContract, LinkingError> {
    let first = expanded
        .first()
        .and_then(|step| crate::program::service::identity_of(step.name.1))
        .ok_or_else(|| {
            located(
                source,
                fragment.output_span,
                trace,
                crate::linking::errors::LinkFault::EmptyFragment,
            )
        })?;
    let result = crate::program::service::identity_of(result_name.1).ok_or_else(|| {
        located(
            source,
            fragment.result.span,
            trace,
            crate::linking::errors::LinkFault::MissingResultIdentity,
        )
    })?;
    let input_contracts = fragment
        .inputs
        .iter()
        .map(|input| {
            let value = inputs
                .0
                .get(crate::program::service::spelling(&input.name))
                .cloned()
                .ok_or_else(|| {
                    located(
                        source,
                        input.span,
                        trace,
                        format!(
                            "relation input `{}` was not bound",
                            crate::program::service::spelling(&input.name)
                        ),
                    )
                })?;
            Ok(FragmentContractInput {
                name: input.name.clone(),
                value,
                relation: input.relation.clone(),
                span: input.span,
            })
        })
        .collect::<Result<Vec<_>, LinkingError>>()?;
    Ok(FragmentContract {
        first,
        result,
        inputs: input_contracts,
        output: fragment.output.clone(),
        output_span: fragment.output_span,
        origin: QueryOrigin {
            source_id: source.clone(),
            span: fragment.output_span,
            trace: shared_trace(Arc::clone(trace)),
        },
    })
}
