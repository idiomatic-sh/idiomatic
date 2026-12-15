//! Pure fragment-expansion helpers: hygienic identity allocation and contract recording.

use crate::binding::types::Bindings;
use crate::linking::errors::LinkingError;
use crate::linking::service::located;
use crate::program::types::{FragmentContract, FragmentContractInput, FragmentProgram, LetStep};
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::{
    QueryOrigin, QuerySourceId, QuerySpan, QueryTraceSite, StepIdentity, StepName,
};
use instrumentation::Instruments;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::checking::service::{
    imports_for, reject_root_cycles, validate_import_targets, validate_step_names,
};
use crate::checking::types::{FragmentChecks, ImportIndex};
use crate::program::types::WrittenProgram;
use crate::rooting::service::assign_root_identities;
use crate::ryo_ql_syntax::types::RyoQlQuery;

/// Mutable work and immutable source lookup shared by all fragment expansions of one root.
pub(crate) struct ExpansionState<'a> {
    /// Parsed declarations indexed by source.
    pub fragments: &'a BTreeMap<QuerySourceId, FragmentProgram>,
    /// Import bindings in each document.
    pub imports: &'a BTreeMap<QuerySourceId, ImportIndex>,
    /// Parameter declarations in the root scope.
    pub root_parameters: &'a [crate::program::types::ParameterDeclaration],
    /// Next unused hygienic identity.
    pub next: &'a mut StepIdentity,
    /// Origin in expansion order.
    pub origins: &'a mut Vec<QueryOrigin>,
    /// Origin by hygienic identity.
    pub step_origins: &'a mut BTreeMap<StepIdentity, QueryOrigin>,
    /// Collected typed fragment boundaries.
    pub contracts: &'a mut Vec<FragmentContract>,
}

/// Call-site arguments for remapping one fragment step.
pub(crate) struct RemapContext<'a> {
    /// Local-to-hygienic step identity map for the current fragment invocation.
    pub identities: &'a BTreeMap<StepIdentity, StepIdentity>,
    /// Bound relation inputs and scalar parameters.
    pub bindings: &'a crate::binding::types::BoundArguments,
    /// Fragment source id for diagnostic attribution.
    pub source: &'a QuerySourceId,
    /// Preceding steps visible in this lexical frame.
    pub preceding: &'a [StepName],
    /// Import/call trace leading to this fragment invocation.
    pub trace: &'a [QueryTraceSite],
}

/// Call-site invocation target for expanding one fragment call.
pub(crate) struct FragmentInvocation<'a> {
    /// Target module id being expanded.
    pub source: &'a QuerySourceId,
    /// Written call expression.
    pub call: &'a crate::query_syntax::types::Call,
    /// Output step name bound at the call site.
    pub result_name: &'a StepName,
    /// Preceding steps visible in the caller's lexical frame.
    pub preceding: &'a [StepName],
    /// Inherited bindings from an enclosing fragment, if any.
    pub inherited: &'a crate::binding::types::BoundArguments,
    /// Shared import/call trace for origins emitted under this invocation.
    pub trace: &'a Arc<[QueryTraceSite]>,
}

/// Validated root linking state before expanding fragment calls.
pub(crate) struct PreparedRootLink {
    /// Logical source id of the root query.
    pub root_id: QuerySourceId,
    /// Root import alias table.
    pub root_imports: ImportIndex,
    /// First unused hygienic step identity.
    pub next: StepIdentity,
}

/// Validate root imports and reserve fresh identities for fragment expansion.
#[derive(Debug)]
pub(crate) struct RootLink<'i, I> {
    /// Instruments supplied by the checker.
    instruments: &'i I,
}
impl<'i, I: Instruments> RootLink<'i, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// Validate root step names, imports, and acyclic target bindings before fragment expansion.
    pub(crate) fn prepare_root_link(
        &self,
        bundle: &RyoQlQuery,
        root: &mut WrittenProgram,
        checks: &FragmentChecks,
    ) -> Result<PreparedRootLink, LinkingError> {
        let point = concat!(module_path!(), stringify!(::prepare_root_link)).into();
        self.instruments.measure(point, || {
            let root_id = crate::ryo_ql_syntax::service::root_id(bundle).clone();
            assign_root_identities(root);
            validate_step_names(&root_id, &root.steps)?;
            let root_imports = imports_for(&root_id, &root.imports)?;
            if let Some(refused) = &checks.refused {
                return Err(refused.clone());
            }
            let own = BTreeMap::from([(root_id.clone(), root_imports.clone())]);
            let own_target = validate_import_targets(bundle, &own);
            match (&checks.target, own_target) {
                (Some(target), Err(_)) if target.source < root_id => {
                    return Err(target.error.clone());
                }
                (_, Err(target_error)) => return Err(target_error),
                (Some(target), Ok(())) => return Err(target.error.clone()),
                (None, Ok(())) => {}
            }
            reject_root_cycles(&root_id, &root_imports, &checks.imports)?;
            if let Some(cycle) = &checks.cycle {
                return Err(cycle.clone());
            }
            let next = StepIdentity::from(
                root.steps
                    .iter()
                    .filter_map(|step| Option::<StepIdentity>::from(step.name.1).map(u64::from))
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1),
            );
            Ok(PreparedRootLink {
                root_id,
                root_imports,
                next,
            })
        })
    }
}

/// Replace source-local identities, preserving the result identity visible at the call.
pub(crate) fn identities(
    fragment: &FragmentProgram,
    source: &QuerySourceId,
    result_name: &StepName,
    trace: &[QueryTraceSite],
    next: &mut StepIdentity,
    call_span: QuerySpan,
) -> Result<BTreeMap<StepIdentity, StepIdentity>, LinkingError> {
    let result_identity =
        Option::<StepIdentity>::from(fragment.result.step.1).ok_or_else(|| {
            located(
                source,
                fragment.result.span,
                trace,
                crate::linking::errors::LinkFault::UndeclaredReturnedStep,
            )
        })?;
    let mut identities = BTreeMap::new();
    for step in &fragment.steps {
        let identity = Option::<StepIdentity>::from(step.name.1).ok_or_else(|| {
            located(
                source,
                step.span,
                trace,
                crate::linking::errors::LinkFault::MissingStepIdentity,
            )
        })?;
        let replacement = if identity == result_identity {
            Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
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
pub(crate) fn contract(
    fragment: &FragmentProgram,
    source: &QuerySourceId,
    result_name: &StepName,
    trace: &Arc<[QueryTraceSite]>,
    expanded: &[LetStep],
    inputs: &Bindings,
) -> Result<FragmentContract, LinkingError> {
    let first = expanded
        .first()
        .and_then(|step| Option::<StepIdentity>::from(step.name.1))
        .ok_or_else(|| {
            located(
                source,
                fragment.output_span,
                trace,
                crate::linking::errors::LinkFault::EmptyFragment,
            )
        })?;
    let result = Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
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
            trace: QueryTrace {
                sites: Arc::clone(trace),
            },
        },
    })
}
