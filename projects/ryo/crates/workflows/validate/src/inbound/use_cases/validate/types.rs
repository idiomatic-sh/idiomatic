//! Plain data types and closed instrumentation vocabularies for `validate`.
use super::constants::{
    OUTCOME_REFUSED, OUTCOME_UNCOMPILABLE, OUTCOME_UNKNOWN_KIND, OUTCOME_VALID, POINT_CHECK,
    POINT_JUDGE, POINT_KINDS, POINT_LOCATE, POINT_SUMMARY, POINT_VALIDATE,
};
use instrumentation::{OutcomeName, PointName};
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::run::types::StepCount;
use ryo_relations::description::types::{HostedRelation, RelationName};
use ryo_ryoql::check::types::{BoundObservationInput, NamedRelationSchema, RefusedQuery};
use ryo_ryoql::query_tokens::types::QueryOrigin;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// One query to validate, as the caller writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateRequest {
    /// The bound observations the query reads; empty when it reads none.
    pub observations: Vec<BoundObservationInput>,
    /// The query text: its root and modules.
    pub text: RyoQlQuery,
    /// The host's relations the query may read.
    pub hosted: Vec<HostedRelation>,
    /// Explicit language-owned schemas, independent of linked kind vocabularies.
    pub named: Vec<NamedRelationSchema>,
}

/// What a valid query uses, for the caller to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateReport {
    /// The catalog and language-named reads, each once, in first use order.
    pub relations: Vec<RelationName>,
    /// The operators the query writes, each once, in first use order.
    pub operators: Vec<OperatorName>,
    /// The typed or runnable step count (`JudgedQuery.steps`).
    pub steps: StepCount,
}

/// Formatting wrapper writing a [`RefusedQuery`] and its attributed source suffix without duplicating byte offsets.
#[derive(Clone, Copy, Debug)]
pub(super) struct RefusedDisplay<'a>(pub &'a RefusedQuery);

/// Named or traced query location shared by error spans and their display.
#[derive(Clone, Copy, Debug)]
pub(super) struct AttributedOrigin<'a>(pub Option<&'a QueryOrigin>);

/// Measuring points for validation and its injected language resolver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidatePoint {
    /// `validate.validate`: the whole call.
    Validate,
    /// `validate.validate.kinds`: asking linked languages for kind vocabularies.
    Kinds,
    /// `validate.validate.check`: running front checks through `CheckOutboundPort::check`.
    Check,
    /// `validate.validate.judge`: lowering and kind-checking through `JudgeOutboundPort::judge`.
    Judge,
    /// `validate.validate.locate`: locating an unknown kind through `CheckOutboundPort::locate`.
    Locate,
    /// `validate.validate.summary`: collecting relations and operators through `CheckOutboundPort::summary`.
    Summary,
}

impl From<ValidatePoint> for PointName {
    fn from(point: ValidatePoint) -> Self {
        match point {
            ValidatePoint::Validate => const { instrumentation::point_literal(POINT_VALIDATE) },
            ValidatePoint::Kinds => const { instrumentation::point_literal(POINT_KINDS) },
            ValidatePoint::Check => const { instrumentation::point_literal(POINT_CHECK) },
            ValidatePoint::Judge => const { instrumentation::point_literal(POINT_JUDGE) },
            ValidatePoint::Locate => const { instrumentation::point_literal(POINT_LOCATE) },
            ValidatePoint::Summary => const { instrumentation::point_literal(POINT_SUMMARY) },
        }
    }
}

/// Crate-private verdict outcomes recorded at `validate.validate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidateOutcome {
    /// Query passed front checks and judge.
    Valid,
    /// Front check or typed judge check refused the query.
    Refused,
    /// Plan lowering or admission could not compile the query.
    Uncompilable,
    /// Query compared a kind word absent from all linked languages.
    UnknownKind,
}

impl From<ValidateOutcome> for OutcomeName {
    fn from(outcome: ValidateOutcome) -> Self {
        match outcome {
            ValidateOutcome::Valid => const { instrumentation::outcome_literal(OUTCOME_VALID) },
            ValidateOutcome::Refused => const { instrumentation::outcome_literal(OUTCOME_REFUSED) },
            ValidateOutcome::Uncompilable => {
                const { instrumentation::outcome_literal(OUTCOME_UNCOMPILABLE) }
            }
            ValidateOutcome::UnknownKind => {
                const { instrumentation::outcome_literal(OUTCOME_UNKNOWN_KIND) }
            }
        }
    }
}
