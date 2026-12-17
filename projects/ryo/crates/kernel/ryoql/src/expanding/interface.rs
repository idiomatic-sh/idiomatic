//! Validate root step names, imports, and acyclic target bindings before fragment expansion.
use super::types::PreparedRootLink;
use crate::binding::types::Bindings;
use crate::checking::types::FragmentChecks;
use crate::linking::errors::LinkingError;
use crate::program::types::FragmentContract;
use crate::program::types::FragmentProgram;
use crate::program::types::LetStep;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use std::collections::BTreeMap;

///
/// # Errors
/// Returns the located diagnostic for an invalid invocation.
/// Validate root step names, imports, and acyclic target bindings before fragment expansion.
pub trait ExpandingServicePort: Send + Sync {
    /// Validate root step names, imports, and acyclic target bindings before fragment expansion.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn prepare_root_link(
        &self,
        bundle: &RyoQlQuery,
        root: &mut WrittenProgram,
        checks: &FragmentChecks,
    ) -> Result<PreparedRootLink, LinkingError>;

    /// Replace source-local identities, preserving the result identity visible at the call.
    ///
    /// # Errors
    /// Reports the first invalid declaration or call with its source location.
    fn identities(
        &self,
        fragment: &FragmentProgram,
        source: &QuerySourceId,
        result_name: &StepName,
        trace: &[QueryTraceSite],
        next: &mut StepIdentity,
        call_span: QuerySpan,
    ) -> Result<BTreeMap<StepIdentity, StepIdentity>, LinkingError>;
    /// Save the fragment's input and output contract for the plan consumer.
    ///
    /// # Errors
    /// Reports the first invalid declaration or call with its source location.
    fn contract(
        &self,
        fragment: &FragmentProgram,
        source: &QuerySourceId,
        result_name: &StepName,
        trace: &QueryTrace,
        expanded: &[LetStep],
        inputs: &Bindings,
    ) -> Result<FragmentContract, LinkingError>;
}
