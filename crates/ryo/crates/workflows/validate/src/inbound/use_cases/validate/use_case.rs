//! The `validate` use case implementation, environment trait, and edge ports bundle.

use super::constants::ANONYMOUS_SOURCE;
use super::errors::ValidateError;
use super::interface::ValidateUseCase;
use super::types::{ValidateOutcome, ValidatePoint, ValidateReport, ValidateRequest};
use crate::outbound::check::interface::CheckPort;
use crate::outbound::judge::interface::JudgePort;
use core::fmt;
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_language::LanguagePort;
use ryo_plan::PlanError;
use ryo_relations::RelationName;
use ryo_ryoql::syntax::service::{query_source_id_text, root, sites};
use ryo_ryoql::{
    Attribution, ByteOffset, CheckError, NamedRelationSchema, QueryRequest, QuerySpan, QueryView,
    RefusedQuery,
};
use ryo_table::{ColumnName, ShapeColumn};
use std::sync::Arc;

/// Static collaborators supplied together so each request uses the same ports and kit.
pub trait ValidateEnv: Send + Sync {
    /// Query checker selected by the edge.
    type Check: CheckPort;
    /// Plan judge selected by the edge.
    type Judge: JudgePort;
    /// Declaration source selected by the edge.
    type Language: LanguagePort;
    /// Measurement kit selected by the edge.
    type Instruments: Instruments;
}

/// Default environment bundle shared by SDK and CLI compositions.
pub struct ValidatePorts<C, J, L, I> {
    /// Checks, summarizes and locates one query.
    pub check: C,
    /// Judges a checked query.
    pub judge: J,
    /// Shares linked declarations with the edge.
    pub language: Arc<L>,
    /// Measures the outer verdict and kinds.
    pub instruments: I,
}

impl<C: CheckPort, J: JudgePort, L: LanguagePort, I: Instruments> ValidateEnv
    for ValidatePorts<C, J, L, I>
{
    type Check = C;
    type Judge = J;
    type Language = L;
    type Instruments = I;
}

impl<C, J, L, I> fmt::Debug for ValidatePorts<C, J, L, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ValidatePorts))
            .finish_non_exhaustive()
    }
}

/// Implements the one public query verdict over the injected environment.
pub struct ValidateUseCaseImpl<E: ValidateEnv> {
    /// Front check, summary, and unknown-kind locator.
    check: E::Check,
    /// Plan lowering and kind-check judge.
    judge: E::Judge,
    /// Linked language vocabularies and named declarations.
    language: E::Language,
    /// Injected measurement kit.
    instruments: E::Instruments,
}

impl<E: ValidateEnv> ValidateUseCaseImpl<E> {
    /// Retains the collaborators across requests.
    #[must_use = "use the constructed validator to check queries"]
    pub const fn new(
        check: E::Check,
        judge: E::Judge,
        language: E::Language,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            check,
            judge,
            language,
            instruments,
        }
    }

    /// Runs kinds collection, front check, judge, and report/error mapping for one query.
    fn checked_verdict(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let kinds_start = self
            .instruments
            .enter(PointName::from(ValidatePoint::Kinds));
        let kinds = self.language.kind_vocabularies();
        self.instruments.leave(kinds_start, &[]);

        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(<&str>::from(root(&request.text)).len()),
        };

        let mut named = request.named;
        for connection in self.language.connections() {
            for declared in connection.walk().named_declarations() {
                named.push(NamedRelationSchema {
                    name: RelationName::from(<&str>::from(declared.name).to_owned()),
                    columns: declared
                        .columns
                        .iter()
                        .map(|column| ShapeColumn {
                            name: ColumnName::from(<&str>::from(column.name).to_owned()),
                            kind: column.kind,
                        })
                        .collect(),
                });
            }
        }

        let asked = QueryRequest {
            text: request.text,
            hosted: request.hosted,
            observations: request.observations,
            named,
        };

        let checked = self
            .check
            .check(asked)
            .map_err(|error| ValidateError::Refused {
                error: RefusedQuery::from(error),
            })?;

        match self.judge.judge(&checked, &kinds) {
            Ok(judged) => {
                let summary = self.check.summary(&checked);
                Ok(ValidateReport {
                    relations: summary.relations,
                    operators: summary.operators,
                    steps: judged.steps,
                })
            }
            Err(PlanError::Refused(error)) => Err(ValidateError::Refused {
                error: RefusedQuery::from(error),
            }),
            Err(PlanError::UnknownKind(unknown)) => {
                let origin = self
                    .check
                    .locate(&checked, QueryView::from(unknown.word.as_ref()));
                let reason = PlanError::UnknownKind(unknown).to_string().into();
                let span = match &origin {
                    Attribution::Located(place)
                        if <&str>::from(query_source_id_text(&place.source_id)).as_bytes()
                            != ANONYMOUS_SOURCE
                            || !sites(&place.trace).is_empty() =>
                    {
                        place.span
                    }
                    Attribution::Located(_) | Attribution::Unlocated => whole,
                };
                Err(ValidateError::UnknownKind {
                    reason,
                    origin,
                    span,
                })
            }
            Err(PlanError::Admission {
                step,
                origin,
                span,
                fault,
            }) => {
                let message = PlanError::Admission {
                    step,
                    origin: Attribution::Unlocated,
                    span,
                    fault,
                }
                .to_string()
                .into();
                let mut error = RefusedQuery::from(CheckError::Invalid { span, message });
                error.origin = origin;
                Err(ValidateError::Uncompilable { error })
            }
            Err(
                refusal @ (PlanError::Unplanned(_)
                | PlanError::MissingEmit
                | PlanError::UnplannedPack(_)),
            ) => Err(ValidateError::Uncompilable {
                error: RefusedQuery::from(CheckError::Invalid {
                    span: whole,
                    message: refusal.to_string().into(),
                }),
            }),
        }
    }
}

impl<E: ValidateEnv> fmt::Debug for ValidateUseCaseImpl<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ValidateUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<E: ValidateEnv> ValidateUseCase for ValidateUseCaseImpl<E> {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let point = PointName::from(ValidatePoint::Validate);
        let start = self.instruments.enter(point);
        let answer = self.checked_verdict(request);
        let outcome = match &answer {
            Ok(_) => ValidateOutcome::Valid,
            Err(ValidateError::Refused { .. }) => ValidateOutcome::Refused,
            Err(ValidateError::Uncompilable { .. }) => ValidateOutcome::Uncompilable,
            Err(ValidateError::UnknownKind { .. }) => ValidateOutcome::UnknownKind,
        };
        self.instruments.outcome(point, OutcomeName::from(outcome));
        self.instruments.leave(start, &[]);
        answer
    }
}
