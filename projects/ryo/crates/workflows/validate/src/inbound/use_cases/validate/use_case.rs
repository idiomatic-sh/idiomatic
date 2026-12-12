//! The `validate` use case implementation, environment trait, and default edge environment.

use super::errors::ValidateError;
use super::interface::ValidateUseCase;
use super::service::{attributed_origin, declarations};
use super::types::{
    ValidateOutcome, ValidatePoint, ValidateReport, ValidateRequest, ValidationContext,
};
use crate::outbound::check::interface::CheckPort;
use crate::outbound::judge::interface::JudgePort;
use core::fmt;
use core::marker::PhantomData;
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_language::LanguagePort;
use ryo_plan::PlanError;
use ryo_ryoql::syntax::service::root;
use ryo_ryoql::{ByteOffset, CheckError, QueryRequest, QuerySpan, QueryView, RefusedQuery};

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

/// Default zero-sized environment selecting four concrete collaborators for SDK and CLI compositions.
pub struct ValidatePorts<C, J, L, I>(PhantomData<fn(C, J, L, I)>);

impl<C, J, L, I> fmt::Debug for ValidatePorts<C, J, L, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ValidatePorts))
            .finish_non_exhaustive()
    }
}

impl<C: CheckPort, J: JudgePort, L: LanguagePort, I: Instruments> ValidateEnv
    for ValidatePorts<C, J, L, I>
{
    type Check = C;
    type Judge = J;
    type Language = L;
    type Instruments = I;
}

/// Implements the one public query verdict over the injected environment.
pub struct ValidateUseCaseImpl<E: ValidateEnv> {
    /// Front check, summary, and unknown-kind locator.
    check: E::Check,
    /// Plan lowering and kind-check judge.
    judge: E::Judge,
    /// Language declarations and worker kit shared by all calls.
    context: ValidationContext<E::Language, E::Instruments>,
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
            context: ValidationContext {
                language,
                instruments,
            },
        }
    }

    /// Runs kinds collection, front check, judge, and report/error mapping for one query.
    fn checked_verdict(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let kinds_start = self
            .context
            .instruments
            .enter(PointName::from(ValidatePoint::Kinds));
        let kinds = self.context.language.kind_vocabularies();
        self.context.instruments.leave(kinds_start, &[]);

        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(<&str>::from(root(&request.text)).len()),
        };

        let named = declarations(&self.context, request.named);

        let asked = QueryRequest {
            text: request.text,
            hosted: request.hosted,
            observations: request.observations,
            named,
        };

        let check_start = self
            .context
            .instruments
            .enter(PointName::from(ValidatePoint::Check));
        let checked_result = self.check.check(asked);
        self.context.instruments.leave(check_start, &[]);
        let checked = checked_result.map_err(|error| ValidateError::Refused {
            error: RefusedQuery::from(error),
        })?;

        let judge_start = self
            .context
            .instruments
            .enter(PointName::from(ValidatePoint::Judge));
        let judged_result = self.judge.judge(&checked, &kinds);
        self.context.instruments.leave(judge_start, &[]);

        match judged_result {
            Ok(judged) => {
                let summary_start = self
                    .context
                    .instruments
                    .enter(PointName::from(ValidatePoint::Summary));
                let summary = self.check.summary(&checked);
                self.context.instruments.leave(summary_start, &[]);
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
                let locate_start = self
                    .context
                    .instruments
                    .enter(PointName::from(ValidatePoint::Locate));
                let origin = self
                    .check
                    .locate(&checked, QueryView::from(unknown.word.as_ref()));
                self.context.instruments.leave(locate_start, &[]);
                let reason = PlanError::UnknownKind(unknown).to_string().into();
                let span = attributed_origin(&origin).map_or(whole, |place| place.span);
                Err(ValidateError::UnknownKind {
                    reason,
                    origin,
                    span,
                })
            }
            Err(refusal @ PlanError::Admission { span, .. }) => {
                let message = refusal.to_string().into();
                let mut error = RefusedQuery::from(CheckError::Invalid { span, message });
                if let PlanError::Admission { origin, .. } = refusal {
                    error.origin = origin;
                }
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
        let start = self.context.instruments.enter(point);
        let answer = self.checked_verdict(request);
        let outcome = match &answer {
            Ok(_) => ValidateOutcome::Valid,
            Err(ValidateError::Refused { .. }) => ValidateOutcome::Refused,
            Err(ValidateError::Uncompilable { .. }) => ValidateOutcome::Uncompilable,
            Err(ValidateError::UnknownKind { .. }) => ValidateOutcome::UnknownKind,
        };
        self.context
            .instruments
            .outcome(point, OutcomeName::from(outcome));
        self.context.instruments.leave(start, &[]);
        answer
    }
}
