//! The `validate` use case implementation.
use super::errors::ValidateError;
use super::interface::ValidateUseCase;
use super::types::{
    AttributedOrigin, ValidateOutcome, ValidatePoint, ValidateReport, ValidateRequest,
};
use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::domain::validation_languages::types::NamedDeclarations;
use crate::outbound::check::interface::CheckOutboundPort;
use crate::outbound::judge::interface::JudgeOutboundPort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_plan::lower::errors::PlanError;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest, RefusedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, ByteOffset, QuerySpan, QueryView};

/// Implements the one public query verdict using the injected ports.
pub(super) struct ValidateUseCaseImpl<
    C: CheckOutboundPort,
    J: JudgeOutboundPort,
    L: ValidationLanguagesServicePort<Instruments = I>,
    I: Instruments,
> {
    /// Front check, summary, and unknown-kind locator.
    check: C,
    /// Plan lowering and kind-check judge.
    judge: J,
    /// Language declarations and worker kit shared by all calls.
    language: L,
    /// Root measurements for validation.
    instruments: I,
}

impl<
    C: CheckOutboundPort,
    J: JudgeOutboundPort,
    L: ValidationLanguagesServicePort<Instruments = I>,
    I: Instruments,
> ValidateUseCaseImpl<C, J, L, I>
{
    /// Retains the collaborators across requests.
    #[must_use = "use the constructed validator to check queries"]
    pub(super) const fn new(check: C, judge: J, language: L, instruments: I) -> Self {
        Self {
            check,
            judge,
            language,
            instruments,
        }
    }

    /// Locate a vocabulary comparison in the linked source.
    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.instruments
            .measure(PointName::from(ValidatePoint::Locate), || {
                self.check.locate(checked, word)
            })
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
            end: ByteOffset::from(<&str>::from(QueryView::from(&request.text)).len()),
        };

        let named = self
            .language
            .declarations(NamedDeclarations(request.named))
            .0;

        let asked = QueryRequest {
            text: request.text,
            hosted: request.hosted,
            observations: request.observations,
            named,
        };

        let check_start = self
            .instruments
            .enter(PointName::from(ValidatePoint::Check));
        let checked_result = self.check.check(asked);
        self.instruments.leave(check_start, &[]);
        let checked = checked_result.map_err(|error| ValidateError::Refused {
            error: RefusedQuery::from(error),
        })?;

        let judge_start = self
            .instruments
            .enter(PointName::from(ValidatePoint::Judge));
        let judged_result = self.judge.judge(&checked, &kinds);
        self.instruments.leave(judge_start, &[]);

        match judged_result {
            Ok(judged) => {
                let summary_start = self
                    .instruments
                    .enter(PointName::from(ValidatePoint::Summary));
                let summary = self.check.summary(&checked);
                self.instruments.leave(summary_start, &[]);
                Ok(ValidateReport {
                    relations: summary.relations,
                    operators: summary.operators,
                    steps: judged.steps,
                })
            }
            Err(PlanError::Refused(error)) => Err(ValidateError::Refused {
                error: RefusedQuery::from(error),
            }),
            Err(PlanError::UnknownField(unknown)) => {
                let origin = self.locate(&checked, QueryView::from(unknown.word.as_ref()));
                let span = AttributedOrigin::from(&origin)
                    .0
                    .map_or(whole, |place| place.span);
                let mut error = RefusedQuery::from(CheckError::Invalid {
                    span,
                    message: PlanError::UnknownField(unknown).to_string().into(),
                });
                error.origin = origin;
                Err(ValidateError::Uncompilable { error })
            }
            Err(PlanError::UnknownKind(unknown)) => {
                let origin = self.locate(&checked, QueryView::from(unknown.word.as_ref()));
                let reason = PlanError::UnknownKind(unknown).to_string().into();
                let span = AttributedOrigin::from(&origin)
                    .0
                    .map_or(whole, |place| place.span);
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

impl<
    C: CheckOutboundPort,
    J: JudgeOutboundPort,
    L: ValidationLanguagesServicePort<Instruments = I>,
    I: Instruments,
> Debug for ValidateUseCaseImpl<C, J, L, I>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ValidateUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<
    C: CheckOutboundPort,
    J: JudgeOutboundPort,
    L: ValidationLanguagesServicePort<Instruments = I>,
    I: Instruments,
> ValidateUseCase for ValidateUseCaseImpl<C, J, L, I>
{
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
