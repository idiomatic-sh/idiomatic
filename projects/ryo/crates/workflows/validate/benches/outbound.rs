//! Component replays for this layer.

pub(crate) mod check;
pub(crate) mod judge;

use crate::inbound::use_cases::validate::{
    CorpusLanguage, RuleAnswers, ValidateInput, ValidateReplay, expected_lines, load_inputs,
};
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{Capture, ComponentKit, OperationId, Preparation, ReplayCase as _, ReplayError};
use ryo_validate::inbound::use_cases::validate::{
    errors::ValidateError,
    types::{ValidateReport, ValidateRequest},
};
/// Stage whose output is checked against the corpus.
#[derive(Clone, Copy)]
pub(crate) enum Adapter {
    /// Front checks precede verification of syntax kinds.
    Check,
    /// The judge validates the entire captured vocabulary.
    Judge,
}

/// A validation sample with a clock selecting the outbound operation under test.
/// The second set of requests is used only by the independent untimed oracle.
pub(crate) struct AdapterInput<L> {
    /// Selected production dispatch and query batch.
    sample: ValidateInput<ComponentKit, L>,
    /// Original requests retained for the untimed oracle.
    pub(crate) requests: Vec<ValidateRequest>,
    /// Unmodified corpus vocabulary.
    pub(crate) kinds: KindVocabularies,
}

impl<L: ryo_plan::lower::interface::LowerServicePort + 'static> AdapterInput<L> {
    /// Load the requested stage and select the recorded rules.
    pub(crate) fn prepare(
        capture: &Capture,
        operation: OperationId,
        single: bool,
        stage: Adapter,
        kit: ComponentKit,
        lower: L,
    ) -> Result<Preparation<Self, RuleAnswers>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        // The unknown-kind control is a valid front check. Link kinds only when
        // measuring judgment, so validation can summarize every checked query.
        let (prefix, kinds) = match stage {
            Adapter::Check => ("CHECK\t", KindVocabularies(Vec::new())),
            Adapter::Judge => ("JUDGE\t", inputs.kinds.clone()),
        };
        let mut rows = expected_lines(capture, prefix)?;
        if inputs.check_requests.len() != inputs.rule_ids.len()
            || rows.len() != inputs.rule_ids.len()
        {
            return Err(ReplayError::new("adapter reference must cover every query"));
        }
        if single {
            inputs.check_requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        if u64::try_from(inputs.check_requests.len()).ok()
            != Some(capture.operation_count(operation)?)
        {
            return Err(ReplayError::new("adapter query count differs from capture"));
        }
        let requests: Vec<_> = inputs
            .check_requests
            .into_iter()
            .map(|request| ValidateRequest {
                text: request.text,
                hosted: request.hosted,
                named: request.named,
                observations: request.observations,
            })
            .collect();
        Ok(Preparation {
            prepared: Self {
                sample: ValidateInput::new(
                    CorpusLanguage::new(kinds, &[]),
                    kit,
                    requests.clone(),
                    lower,
                ),
                requests,
                kinds: inputs.kinds,
            },
            expected: RuleAnswers {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    /// Validate the batch and lend the original inputs to verification.
    pub(crate) fn run(&mut self) -> (Vec<Result<ValidateReport, ValidateError>>, &Self) {
        (ValidateReplay::run(&mut self.sample), self)
    }
}
