//! Replay the production adapter through validation with only its own clock selected.
use super::{Adapter, AdapterInput};
use crate::inbound::use_cases::validate::{
    CorpusLanguage, RuleAnswers, check_service, lower_service, matches_rows,
};
use instrumentation::Off;
use ryo_operators::LogicalProgram;
use ryo_plan::lower::{
    errors::PlanError,
    interface::LowerServicePort,
    types::{JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule},
};
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::CheckedQuery;
use ryo_validate::inbound::use_cases::validate::{
    errors::ValidateError, interface::ValidateUseCase as _, types::ValidateReport,
};

use std::sync::Mutex;

/// Retain the complete judge answer only on the untimed verification pass.
struct JudgeProbe<'a, L> {
    /// Production planner selected for the verification pass.
    inner: L,
    /// Complete judgments in request order.
    observed: &'a Mutex<Vec<Result<JudgedQuery, PlanError>>>,
    /// Keep a mismatched vocabulary as a failed oracle check.
    mismatched: &'a std::sync::atomic::AtomicBool,
    /// Independent expected vocabulary.
    vocabularies: &'a KindVocabularies,
}
impl<L: LowerServicePort> LowerServicePort for JudgeProbe<'_, L> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.inner.lower(request)
    }
    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        self.inner.logical(plan, rules, then)
    }
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        if kinds != self.vocabularies {
            self.mismatched
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let answer = self.inner.judge(query, kinds);
        self.observed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(answer.clone());
        answer
    }
}

/// Replay one real adapter call or the complete recorded batch.
pub(crate) struct JudgeReplay<const SINGLE: bool = false>;
impl<const SINGLE: bool, L: LowerServicePort + 'static> ReplayCase<RecordingKit, (RecordingKit, L)>
    for JudgeReplay<SINGLE>
{
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.judge.plan"
    } else {
        "validate.judge"
    });
    type Prepared = AdapterInput<L>;
    type Expected = RuleAnswers;
    type Output<'a> = (
        Vec<Result<ValidateReport, ValidateError>>,
        &'a AdapterInput<L>,
    );
    fn prepare(
        capture: &Capture,
        (kit, lower): (RecordingKit, L),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let clock = if SINGLE {
            kit.at_point("validate.judge.plan")
        } else {
            kit.at_batch_point("validate.judge.plan")
        };
        AdapterInput::prepare(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, L)>>::OPERATION,
            SINGLE,
            Adapter::Judge,
            clock,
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
        let mismatched = std::sync::atomic::AtomicBool::new(false);
        let probe = ryo_validate::factory::new(
            check_service(),
            JudgeProbe {
                inner: lower_service(),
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
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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
        matches_rows(checks, "judge-steps-and-headings", &expected.rows, &found);
    }
}
