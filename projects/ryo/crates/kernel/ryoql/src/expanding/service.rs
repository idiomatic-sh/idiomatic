//! Pure fragment-expansion helpers: hygienic identity allocation and contract recording.
use super::interface::ExpandingServicePort;
use super::types::PreparedRootLink;
use crate::binding::types::Bindings;
use crate::checking::interface::CheckingServicePort;
use crate::checking::types::FragmentChecks;
use crate::linking::errors::LinkFault;
use crate::linking::errors::LinkingError;
use crate::linking::types::Refusal;
use crate::program::types::FragmentContract;
use crate::program::types::FragmentContractInput;
use crate::program::types::FragmentProgram;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::rooting::interface::RootingServicePort;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use instrumentation::Instruments;
use std::collections::BTreeMap;

/// Validate root imports and reserve fresh identities for fragment expansion.
#[derive(Debug)]
pub(super) struct ExpandingService<R, C, I> {
    /// Instruments supplied by the checker.
    /// Selected by the caller.
    checking: C,
    /// Selected by the caller.
    rooting: R,
    /// Record calls for the selected instrumentation kit.
    instruments: I,
}
impl<R: RootingServicePort, C: CheckingServicePort, I: Instruments> ExpandingService<R, C, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(rooting: R, checking: C, instruments: I) -> Self {
        Self {
            checking,
            rooting,
            instruments,
        }
    }
}
impl<R: RootingServicePort, C: CheckingServicePort, I: Instruments> ExpandingServicePort
    for ExpandingService<R, C, I>
{
    /// Validate root step names, imports, and acyclic target bindings before fragment expansion.
    fn prepare_root_link(
        &self,
        bundle: &RyoQlQuery,
        root: &mut WrittenProgram,
        checks: &FragmentChecks,
    ) -> Result<PreparedRootLink, LinkingError> {
        let point = concat!(module_path!(), stringify!(::prepare_root_link)).into();
        self.instruments.measure(point, || {
            let root_id = bundle.root.id.clone();
            self.rooting.assign_root_identities(root);
            let root_imports = self.checking.validate_root(bundle, root, checks)?;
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

    /// Replace source-local identities, preserving the result identity visible at the call.
    fn identities(
        &self,
        fragment: &FragmentProgram,
        source: &QuerySourceId,
        result_name: &StepName,
        trace: &[QueryTraceSite],
        next: &mut StepIdentity,
        call_span: QuerySpan,
    ) -> Result<BTreeMap<StepIdentity, StepIdentity>, LinkingError> {
        let result_identity =
            Option::<StepIdentity>::from(fragment.result.step.1).ok_or_else(|| {
                LinkingError::from(Refusal {
                    source_id: source,
                    span: fragment.result.span,
                    trace,
                    message: LinkFault::UndeclaredReturnedStep,
                })
            })?;
        let mut identities = BTreeMap::new();
        for step in &fragment.steps {
            let identity = Option::<StepIdentity>::from(step.name.1).ok_or_else(|| {
                LinkingError::from(Refusal {
                    source_id: source,
                    span: step.span,
                    trace,
                    message: LinkFault::MissingStepIdentity,
                })
            })?;
            let replacement = if identity == result_identity {
                Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
                    LinkingError::from(Refusal {
                        source_id: source,
                        span: call_span,
                        trace,
                        message: LinkFault::MissingCallIdentity,
                    })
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
        &self,
        fragment: &FragmentProgram,
        source: &QuerySourceId,
        result_name: &StepName,
        trace: &QueryTrace,
        expanded: &[LetStep],
        inputs: &Bindings,
    ) -> Result<FragmentContract, LinkingError> {
        let first = expanded
            .first()
            .and_then(|step| Option::<StepIdentity>::from(step.name.1))
            .ok_or_else(|| {
                LinkingError::from(Refusal {
                    source_id: source,
                    span: fragment.output_span,
                    trace: trace.as_ref(),
                    message: LinkFault::EmptyFragment,
                })
            })?;
        let result = Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
            LinkingError::from(Refusal {
                source_id: source,
                span: fragment.result.span,
                trace: trace.as_ref(),
                message: LinkFault::MissingResultIdentity,
            })
        })?;
        let input_contracts = fragment
            .inputs
            .iter()
            .map(|input| {
                let value = inputs.0.get(input.name.as_ref()).cloned().ok_or_else(|| {
                    LinkingError::from(Refusal {
                        source_id: source,
                        span: input.span,
                        trace: trace.as_ref(),
                        message: format!("relation input `{}` was not bound", input.name.as_ref()),
                    })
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
                trace: trace.clone(),
            },
        })
    }
}
