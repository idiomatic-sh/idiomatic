//! Replay the production adapter through validation with only its own clock selected.
use super::{Adapter, AdapterInput};
use crate::inbound::use_cases::validate;
use crate::inbound::use_cases::validate::{CorpusLanguage, RuleAnswers};
use instrumentation::Off;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_plan::lower::errors::{PlanError, UnknownKind};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    JudgedQuery, LogicalInputs, LowerRequest, Plan, PreparedLogical, WorkerRule,
};
use ryo_relations::description::types::{KindVocabularies, KindWord};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;

/// Force the production locate branch in the untimed attribution probe.
struct LocateProbe<L> {
    /// Production planner selected for the verification pass.
    inner: L,
    /// Captured kind used for the location check.
    word: KindWord,
}
impl<L: LowerServicePort> LowerServicePort for LocateProbe<L> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.inner.lower(request)
    }
    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        self.inner.logical(plan, rules)
    }
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        self.inner.program(inputs)
    }
    fn judge(&self, _: &CheckedQuery, _: &KindVocabularies) -> Result<JudgedQuery, PlanError> {
        Err(PlanError::UnknownKind(UnknownKind {
            word: self.word.clone(),
            languages: Vec::new(),
        }))
    }
}

/// Replay one real adapter call or the complete recorded batch.
pub(crate) struct CheckReplay<const SINGLE: bool = false>;
impl<const SINGLE: bool, C: CheckServicePort + 'static, L: LowerServicePort + 'static>
    ReplayCase<RecordingKit, (RecordingKit, C, L)> for CheckReplay<SINGLE>
{
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.check.ryoql"
    } else {
        "validate.check"
    });
    type Prepared = AdapterInput<C, L>;
    type Expected = RuleAnswers;
    type Output<'a> = (
        Vec<Result<ValidateReport, ValidateError>>,
        &'a AdapterInput<C, L>,
    );
    fn prepare(
        capture: &Capture,
        (kit, check, lower): (RecordingKit, C, L),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let clock = if SINGLE {
            kit.at_point("validate.check.ryoql")
        } else {
            kit.at_batch_point("validate.check.ryoql")
        };
        AdapterInput::prepare(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, C, L)>>::OPERATION,
            SINGLE,
            Adapter::Check,
            clock,
            check,
            lower,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.run()
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (reports, inputs): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let word = inputs
            .kinds
            .0
            .first()
            .and_then(|vocabulary| vocabulary.kinds.first())
            .cloned()
            .unwrap_or_else(|| KindWord::from(String::from("missing_kind")));
        let probe = ryo_validate::factory::new(
            validate::check_service(),
            LocateProbe {
                inner: validate::lower_service(),
                word,
            },
            CorpusLanguage::new(inputs.kinds.clone(), &[]),
            Off,
        );
        if reports.len() != expected.rule_ids.len() || reports.len() != inputs.requests.len() {
            checks.check(
                "check-summary-and-locate",
                Err(ReplayError::new("wrong number of check results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(reports.len());
        for ((rule_id, report), request) in
            expected.rule_ids.iter().zip(reports).zip(&inputs.requests)
        {
            let attribution_probe = probe.validate(request.clone());
            if let Err(ValidateError::Refused { error }) = &report
                && attribution_probe == report
            {
                found.push(format!("CHECK\t{rule_id}\trefused={error}"));
                continue;
            }
            let (Ok(summary), Err(ValidateError::UnknownKind { origin, .. })) =
                (report, attribution_probe)
            else {
                checks.check(
                    "check-summary-and-locate",
                    Err(ReplayError::new(
                        "expected a valid summary and a located or unlocated probe",
                    )),
                );
                return;
            };
            let relations = summary
                .relations
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            let operators = summary
                .operators
                .iter()
                .map(|op| format!("{op:?}"))
                .collect::<Vec<_>>()
                .join(",");
            let located = match origin {
                Attribution::Located(_) => "located",
                Attribution::Unlocated => "unlocated",
            };
            found.push(format!(
                "CHECK\t{rule_id}\trelations={relations}\toperators={operators}\tlocated={located}"
            ));
        }
        validate::matches_rows(checks, "check-summary-and-locate", &expected.rows, &found);
    }
}
