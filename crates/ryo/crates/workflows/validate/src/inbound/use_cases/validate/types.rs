//! Plain data types and closed instrumentation vocabularies for `validate`.

use super::constants::{
    ANONYMOUS_SOURCE, OUTCOME_REFUSED, OUTCOME_UNCOMPILABLE, OUTCOME_UNKNOWN_KIND, OUTCOME_VALID,
    POINT_KINDS, POINT_VALIDATE,
};
use core::fmt;
use instrumentation::{OutcomeName, PointName, outcome_literal, point_literal};
use ryo_operators::{OperatorName, StepCount};
use ryo_relations::{HostedRelation, RelationName};
use ryo_ryoql::syntax::service::{query_source_id_text, sites};
use ryo_ryoql::{Attribution, BoundObservationInput, NamedRelationSchema, RyoQlQuery};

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

/// Formatting wrapper appending the source and byte suffix once for named or traced attributions.
#[derive(Clone, Copy, Debug)]
pub(super) struct LocatedSuffix<'a>(pub &'a Attribution);

impl fmt::Display for LocatedSuffix<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Attribution::Located(origin)
                if <&str>::from(query_source_id_text(&origin.source_id)).as_bytes()
                    != ANONYMOUS_SOURCE
                    || !sites(&origin.trace).is_empty() =>
            {
                write!(
                    f,
                    " in query source `{}` at byte {}",
                    <&str>::from(query_source_id_text(&origin.source_id)),
                    usize::from(origin.span.start),
                )
            }
            Attribution::Located(_) | Attribution::Unlocated => Ok(()),
        }
    }
}

/// Crate-private measuring points emitted by [`super::use_case::ValidateUseCaseImpl`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidatePoint {
    /// `validate.validate`: the whole call.
    Validate,
    /// `validate.validate.kinds`: asking linked languages for kind vocabularies.
    Kinds,
}

impl From<ValidatePoint> for PointName {
    fn from(point: ValidatePoint) -> Self {
        match point {
            ValidatePoint::Validate => const { point_literal(POINT_VALIDATE) },
            ValidatePoint::Kinds => const { point_literal(POINT_KINDS) },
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
            ValidateOutcome::Valid => const { outcome_literal(OUTCOME_VALID) },
            ValidateOutcome::Refused => const { outcome_literal(OUTCOME_REFUSED) },
            ValidateOutcome::Uncompilable => const { outcome_literal(OUTCOME_UNCOMPILABLE) },
            ValidateOutcome::UnknownKind => const { outcome_literal(OUTCOME_UNKNOWN_KIND) },
        }
    }
}
