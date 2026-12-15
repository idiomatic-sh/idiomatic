//! Front-check requests, checked programs, observation inputs and refusals.
use crate::parse::types::ParsedModules;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::OwnedSpelling;
use crate::ryo_ql_syntax::types::{ParameterType, QuerySourceId, QuerySpan, RyoQlQuery};
/// Checked Query.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedQuery {
    /// Source.
    pub source: QuerySourceId,
    /// Root.
    pub root: WrittenProgram,
    /// Modules.
    pub modules: ParsedModules,
    /// Linked.
    pub linked: WrittenProgram,
    /// Parameters.
    pub parameters: Vec<PlanParameter>,
    /// Observations.
    pub observations: Vec<BoundObservationInput>,
    /// Hosted.
    pub hosted: Vec<ryo_relations::description::types::HostedRelation>,
    /// Named.
    pub named: Vec<NamedRelationSchema>,
}
/// Query Request.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryRequest {
    /// Text.
    pub text: RyoQlQuery,
    /// Hosted.
    pub hosted: Vec<ryo_relations::description::types::HostedRelation>,
    /// Observations.
    pub observations: Vec<BoundObservationInput>,
    /// Named.
    pub named: Vec<NamedRelationSchema>,
}
/// Named Relation Schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedRelationSchema {
    /// Name.
    pub name: ryo_relations::description::types::RelationName,
    /// Columns.
    pub columns: Vec<ryo_table::table::types::ShapeColumn>,
}
/// Query Summary.
#[derive(Debug)]
pub struct QuerySummary {
    /// Relations.
    pub relations: Vec<ryo_relations::description::types::RelationName>,
    /// Operators.
    pub operators: Vec<ryo_operators::OperatorName>,
}
/// Bound Observation Input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundObservationInput {
    /// Name.
    pub name: ObservationBindingName,
    /// Columns.
    pub columns: Vec<ObservationColumn>,
    /// Scope.
    pub scope: ryo_operators::StepScope,
}
/// Observation Column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObservationColumn {
    /// Name.
    pub name: ryo_table::table::types::ColumnName,
    /// Kind.
    pub kind: ryo_table::table::types::CellKind,
}
/// Plan Parameter.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlanParameter {
    /// Name.
    pub name: ryo_operators::ParameterName,
    /// Kind.
    pub kind: ParameterType,
}
/// Refused Query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedQuery {
    /// Kind.
    pub kind: RefusedKind,
    /// Message.
    pub message: RefusalMessage,
    /// Span.
    pub span: QuerySpan,
    /// Origin.
    pub origin: Attribution,
}
/// The external source to bind in this request.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationBindingName(OwnedSpelling);
impl AsRef<OwnedSpelling> for ObservationBindingName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for ObservationBindingName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<ObservationBindingName> for OwnedSpelling {
    fn from(value: ObservationBindingName) -> Self {
        value.0
    }
}

/// Classification of a public refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedKind {
    /// Unreadable source.
    Syntax,
    /// Unknown catalog or host relation.
    UnknownRelation,
    /// Incompatible types.
    Type,
    /// Other invalid query.
    Invalid,
}
pub use crate::query_tokens::types::{ObservationName, RefusalMessage};
