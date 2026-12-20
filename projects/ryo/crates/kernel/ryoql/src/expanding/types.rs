//! Runtime data for module expansion.
use crate::checking::types::ImportIndex;
use crate::fragment_binding::types::BoundArguments;
use crate::program::types::FragmentContract;
use crate::program::types::FragmentPrograms;
use crate::program::types::ParameterDeclaration;
use crate::query_syntax::types::Call;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use std::collections::BTreeMap;
use std::sync::Arc;
/// Mapping from fragment-local step identities to hygienic linked identities.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepIdentityMap(pub BTreeMap<StepIdentity, StepIdentity>);

/// Mutable work and immutable source lookup shared by all fragment expansions of one root.
pub(crate) struct ExpansionState<'a> {
    /// Parsed declarations indexed by source.
    pub fragments: &'a FragmentPrograms,
    /// Import bindings in each document.
    pub imports: &'a BTreeMap<QuerySourceId, ImportIndex>,
    /// Parameter declarations in the root scope.
    pub root_parameters: &'a [ParameterDeclaration],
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
    pub identities: &'a StepIdentityMap,
    /// Bound relation inputs and scalar parameters.
    pub bindings: &'a BoundArguments,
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
    pub call: &'a Call,
    /// Output step name bound at the call site.
    pub result_name: &'a StepName,
    /// Preceding steps visible in the caller's lexical frame.
    pub preceding: &'a [StepName],
    /// Inherited bindings from an enclosing fragment, if any.
    pub inherited: &'a BoundArguments,
    /// Shared import/call trace for origins emitted under this invocation.
    pub trace: &'a Arc<[QueryTraceSite]>,
}

/// Validated root linking state before expanding fragment calls.
#[derive(Debug)]
pub struct PreparedRootLink {
    /// Logical source id of the root query.
    pub root_id: QuerySourceId,
    /// Root import alias table.
    pub root_imports: ImportIndex,
    /// Checked aliases for each fragment.
    pub fragment_imports: BTreeMap<QuerySourceId, ImportIndex>,
    /// First unused hygienic step identity.
    pub next: StepIdentity,
}
