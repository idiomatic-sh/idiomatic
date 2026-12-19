//! Front-check requests, checked programs, observation inputs and refusals.
use crate::parse::types::ParsedModules;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::RefusalMessage;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use crate::ryo_ql_syntax::types::ParameterType;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;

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
    pub hosted: Vec<HostedRelation>,
    /// Named.
    pub named: Vec<NamedRelationSchema>,
}
/// Query Request.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryRequest {
    /// Text.
    pub text: RyoQlQuery,
    /// Hosted.
    pub hosted: Vec<HostedRelation>,
    /// Observations.
    pub observations: Vec<BoundObservationInput>,
    /// Named.
    pub named: Vec<NamedRelationSchema>,
}
/// Named Relation Schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedRelationSchema {
    /// Name.
    pub name: RelationName,
    /// Columns.
    pub columns: Vec<ShapeColumn>,
}
/// Query Summary.
#[derive(Debug)]
pub struct QuerySummary {
    /// Relations.
    pub relations: Vec<RelationName>,
    /// Operators.
    pub operators: Vec<OperatorName>,
}
/// Bound Observation Input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundObservationInput {
    /// Name.
    pub name: ObservationBindingName,
    /// Columns.
    pub columns: Vec<ObservationColumn>,
    /// Scope.
    pub scope: StepScope,
}
/// Observation Column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObservationColumn {
    /// Name.
    pub name: ColumnName,
    /// Kind.
    pub kind: CellKind,
}
/// Plan Parameter.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlanParameter {
    /// Name.
    pub name: ParameterName,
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
pub struct ObservationBindingName(pub(crate) Box<str>);
impl AsRef<str> for ObservationBindingName {
    fn as_ref(&self) -> &str {
        &self.0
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

/// Relation metadata, operator resolution and shape discovery.
#[derive(Debug)]
pub struct CheckCatalogs<C, O, L> {
    /// Resolve built-in relation descriptions.
    pub catalog: C,
    /// Look up registered operations.
    pub operators: O,
    /// Inspect operator input and output shapes.
    pub operation_shapes: L,
}

/// Comparison lookup, observation input checks and validation.
#[derive(Debug)]
pub struct InputChecks<T, V, A> {
    /// Locate bound comparison sites.
    pub conditions: T,
    /// Validate observation inputs.
    pub inputs: V,
    /// Check references and argument types.
    pub validation: A,
}

/// Import validation, expansion, linking and attribution.
#[derive(Debug)]
pub struct ModuleChecks<D, F, G, R> {
    /// Check fragment names and imports.
    pub checking: D,
    /// Expand hygienic fragment calls.
    pub expanding: F,
    /// Resolve module targets and traces.
    pub linking: G,
    /// Attribute the root and assign identities.
    pub rooting: R,
}

/// Fragment argument binding and substitution.
#[derive(Debug)]
pub struct CallBinding<B, M> {
    /// Bind fragment arguments to parameters.
    pub binding: B,
    /// Rewrite references after expansion.
    pub remapping: M,
}
