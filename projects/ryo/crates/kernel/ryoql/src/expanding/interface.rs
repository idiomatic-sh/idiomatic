//! Reserve fresh identities and retain checked imports for expansion.
use super::types::PreparedRootLink;
use crate::checking::types::ImportIndexes;
use crate::fragment_binding::types::Bindings;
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

/// Reserve fresh identities and retain checked imports for expansion.
pub trait ExpandingServicePort: Send + Sync {
    /// Reserve fresh identities from the parsed root and retain the selected checker's indexes.
    /// The next unused identity must remain representable after every reservation.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn prepare_root_link(
        &self,
        bundle: &RyoQlQuery,
        root: &WrittenProgram,
        checks: Result<ImportIndexes, LinkingError>,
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
