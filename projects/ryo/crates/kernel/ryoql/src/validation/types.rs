//! The types of the `validation` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::check::types::BoundObservationInput;
use crate::check::types::NamedRelationSchema;
use crate::check::types::PlanParameter;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::StepName;
use ryo_relations::description::types::HostedRelation;

/// What a program's checks need to know about its inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known<'a> {
    /// Whether step references must already carry linker-assigned identities.
    pub linking: Linking,
    /// The names of the steps defined so far.
    pub steps: Vec<&'a StepName>,
    /// Caller-declared typed sources.
    pub named: &'a [NamedRelationSchema],
    /// Whole-root span for conflicting caller-provided declarations.
    pub span: QuerySpan,
    /// Language-provided sources, in caller order.
    pub hosted: &'a [HostedRelation],
    /// Exact typed external sources declared by this compilation request, not host tables.
    pub observations: &'a [BoundObservationInput],
}

/// Whether a relation name was already resolved by named, hosted, or observation declarations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeclaredRelationStatus {
    /// Found among named schemas, hosted relations, or bound observation inputs.
    Declared,
    /// Must be looked up in the built-in catalog.
    NeedsCatalog,
}

/// Resolved plan parameters validated against a linked program.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanParameters(pub Vec<PlanParameter>);
