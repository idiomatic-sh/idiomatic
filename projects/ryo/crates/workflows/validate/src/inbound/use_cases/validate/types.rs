//! Plain data types and closed instrumentation vocabularies for `validate`.

use super::constants::{
    OUTCOME_REFUSED, OUTCOME_UNCOMPILABLE, OUTCOME_UNKNOWN_KIND, OUTCOME_VALID, POINT_CHECK,
    POINT_JUDGE, POINT_KINDS, POINT_LOCATE, POINT_SUMMARY, POINT_VALIDATE,
};
use super::service::{attributed_origin, write_located_suffix, write_refused_query};
use core::fmt;
use instrumentation::{OutcomeName, PointName, outcome_literal, point_literal};
use ryo_operators::{OperatorName, StepCount};
use ryo_relations::{HostedRelation, RelationName};
use ryo_ryoql::{
    Attribution, BoundObservationInput, NamedRelationSchema, RefusedQuery, RyoQlQuery,
};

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

impl fmt::Display for RefusedDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_refused_query(self.0, f)
    }
}

/// Formatting wrapper appending the source and byte suffix once for named or traced attributions.
#[derive(Clone, Copy, Debug)]
pub(super) struct LocatedSuffix<'a>(pub &'a Attribution);

impl fmt::Display for LocatedSuffix<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match attributed_origin(self.0) {
            Some(origin) => write_located_suffix(origin, f),
            None => Ok(()),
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
    /// `validate.validate.check`: running front checks through `CheckPort::check`.
    Check,
    /// `validate.validate.judge`: lowering and kind-checking through `JudgePort::judge`.
    Judge,
    /// `validate.validate.locate`: locating an unknown kind through `CheckPort::locate`.
    Locate,
    /// `validate.validate.summary`: collecting relations and operators through `CheckPort::summary`.
    Summary,
}

impl From<ValidatePoint> for PointName {
    fn from(point: ValidatePoint) -> Self {
        match point {
            ValidatePoint::Validate => const { point_literal(POINT_VALIDATE) },
            ValidatePoint::Kinds => const { point_literal(POINT_KINDS) },
            ValidatePoint::Check => const { point_literal(POINT_CHECK) },
            ValidatePoint::Judge => const { point_literal(POINT_JUDGE) },
            ValidatePoint::Locate => const { point_literal(POINT_LOCATE) },
            ValidatePoint::Summary => const { point_literal(POINT_SUMMARY) },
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
