//! Replay the production adapter through validation with only its own clock selected.
use super::{Adapter, AdapterInput};
use crate::inbound::use_cases::validate;
use crate::inbound::use_cases::validate::{CorpusLanguage, RuleAnswers};
use instrumentation::Off;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    JudgedQuery, LogicalInputs, LowerRequest, Plan, PreparedLogical, WorkerRule,
};
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// Retain the complete judge answer only on the untimed verification pass.
struct JudgeProbe<'a, L> {
    /// Production planner selected for the verification pass.
    inner: L,
    /// Complete judgments in request order.
    observed: &'a Mutex<Vec<Result<JudgedQuery, PlanError>>>,
    /// Keep a mismatched vocabulary as a failed oracle check.
    mismatched: &'a AtomicBool,
    /// Independent expected vocabulary.
    vocabularies: &'a KindVocabularies,
}
impl<L: LowerServicePort> LowerServicePort for JudgeProbe<'_, L> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.inner.lower(request)
    }
    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        self.inner.logical(plan, rules)
    }
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        self.inner.program(inputs)
    }
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        if kinds != self.vocabularies {
            self.mismatched.store(true, Ordering::Relaxed);
        }
        let answer = self.inner.judge(query, kinds);
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(answer.clone());
        answer
    }
}

/// Replay one real adapter call or the complete recorded batch.
pub(crate) struct JudgeReplay<const SINGLE: bool = false>;
impl<const SINGLE: bool, C: CheckServicePort + 'static, L: LowerServicePort + 'static>
    ReplayCase<RecordingKit, (RecordingKit, C, L)> for JudgeReplay<SINGLE>
{
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.judge.plan"
    } else {
        "validate.judge"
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
            kit.at_point("validate.judge.plan")
        } else {
            kit.at_batch_point("validate.judge.plan")
        };
        AdapterInput::prepare(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, C, L)>>::OPERATION,
            SINGLE,
            Adapter::Judge,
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
        let observed = Mutex::new(Vec::new());
        let mismatched = AtomicBool::new(false);
        let probe = ryo_validate::factory::new(
            validate::check_service(),
            JudgeProbe {
                inner: validate::lower_service(),
                observed: &observed,
                mismatched: &mismatched,
                vocabularies: &inputs.kinds,
            },
            CorpusLanguage::new(inputs.kinds.clone(), &[]),
            Off,
        );
        if !inputs
            .requests
            .iter()
            .map(|request| probe.validate(request.clone()))
            .eq(reports)
        {
            checks.check(
                "judge-steps-and-headings",
                Err(ReplayError::new(
                    "measured and observed validation disagree",
                )),
            );
            return;
        }
        drop(probe);
        if mismatched.into_inner() {
            checks.check(
                "judge-steps-and-headings",
                Err(ReplayError::new(
                    "judge did not receive the captured vocabulary",
                )),
            );
            return;
        }
        let actual = observed
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        if actual.len() != expected.rule_ids.len() {
            checks.check(
                "judge-steps-and-headings",
                Err(ReplayError::new("wrong number of judge results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(judged) => {
                    let headings = judged
                        .headings
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    found.push(format!(
                        "JUDGE\t{rule_id}\tsteps={}\theadings={headings}",
                        u64::from(judged.steps),
                    ));
                }
                Err(error) => found.push(format!("JUDGE\t{rule_id}\trefused={error}")),
            }
        }
        validate::matches_rows(checks, "judge-steps-and-headings", &expected.rows, &found);
    }
}
