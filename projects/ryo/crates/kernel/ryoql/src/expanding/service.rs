//! Pure fragment-expansion helpers: hygienic identity allocation and contract recording.
use super::interface::ExpandingServicePort;
use super::types::PreparedRootLink;
use super::types::StepIdentityMap;
use crate::checking::types::ImportIndexes;
use crate::fragment_binding::types::Bindings;
use crate::linking::errors::LinkFault;
use crate::linking::errors::LinkingError;
use crate::linking::types::{LinkFailure, LinkRefusal};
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
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use instrumentation::Instruments;
use std::collections::BTreeMap;

/// Retain validated imports and reserve fresh identities for fragment expansion.
#[derive(Debug)]
pub(super) struct ExpandingService<I> {
    /// Record calls for the selected instrumentation kit.
    instruments: I,
}
impl<I: Instruments> ExpandingService<I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ExpandingServicePort for ExpandingService<I> {
    /// Reserve fresh identities and retain checked imports for expansion.
    fn prepare_root_link(
        &self,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        checks: Result<ImportIndexes, LinkingError>,
    ) -> Result<PreparedRootLink, LinkingError> {
        let point = concat!(module_path!(), stringify!(::prepare_root_link)).into();
        self.instruments.measure(point, || {
            let source = &bundle.root.id;
            let ImportIndexes {
                root: root_imports,
                fragments: fragment_imports,
            } = checks?;
            let mut next = 1;
            for step in &root.steps {
                let Some(identity) = Option::<StepIdentity>::from(step.name.1) else {
                    return Err(LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: step.span,
                        trace: &[],
                        message: LinkFault::MissingRootIdentity,
                    })
                    .0);
                };
                let successor = u64::from(identity).checked_add(1).ok_or_else(|| {
                    LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: step.span,
                        trace: &[],
                        message: LinkFault::ExhaustedStepIdentities,
                    })
                    .0
                })?;
                next = next.max(successor);
            }
            Ok(PreparedRootLink {
                root_id: source.clone(),
                root_imports,
                fragment_imports,
                next: StepIdentity::from(next),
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
    ) -> Result<StepIdentityMap, LinkingError> {
        let result_identity =
            Option::<StepIdentity>::from(fragment.result.step.1).ok_or_else(|| {
                LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: fragment.result.span,
                    trace,
                    message: LinkFault::UndeclaredReturnedStep,
                })
                .0
            })?;
        let mut identities = BTreeMap::new();
        let mut available = *next;
        for step in &fragment.steps {
            let identity = Option::<StepIdentity>::from(step.name.1).ok_or_else(|| {
                LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: step.span,
                    trace,
                    message: LinkFault::MissingStepIdentity,
                })
                .0
            })?;
            let replacement = if identity == result_identity {
                Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
                    LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call_span,
                        trace,
                        message: LinkFault::MissingCallIdentity,
                    })
                    .0
                })?
            } else {
                let fresh = available;
                available =
                    StepIdentity::from(u64::from(fresh).checked_add(1).ok_or_else(|| {
                        LinkFailure::from(LinkRefusal {
                            source_id: source,
                            span: step.span,
                            trace,
                            message: LinkFault::ExhaustedStepIdentities,
                        })
                        .0
                    })?);
                fresh
            };
            let _previous_identity = identities.insert(identity, replacement);
        }

        *next = available;
        Ok(StepIdentityMap(identities))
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
                LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: fragment.output_span,
                    trace: trace.as_ref(),
                    message: LinkFault::EmptyFragment,
                })
                .0
            })?;
        let result = Option::<StepIdentity>::from(result_name.1).ok_or_else(|| {
            LinkFailure::from(LinkRefusal {
                source_id: source,
                span: fragment.result.span,
                trace: trace.as_ref(),
                message: LinkFault::MissingResultIdentity,
            })
            .0
        })?;
        let input_contracts = fragment
            .inputs
            .iter()
            .map(|input| {
                let value = inputs.0.get(input.name.as_ref()).cloned().ok_or_else(|| {
                    LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: input.span,
                        trace: trace.as_ref(),
                        message: format!("relation input `{}` was not bound", input.name.as_ref()),
                    })
                    .0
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
