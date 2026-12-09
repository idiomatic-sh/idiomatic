//! Replay the `check` outbound port (`check`, `summary`, `locate`) across all four corpora.

use crate::inbound::use_cases::validate::{
    check_service, expected_lines, load_inputs, matches_rows,
};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Attribution, CheckError, QueryRequest, QuerySummary, QueryView};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::check::interface::CheckPort;
use std::marker::PhantomData;

/// Replay case measuring `CheckPort::check`, `summary`, and `locate` via `factory::ryoql`.
pub(crate) struct CheckReplay<I>(PhantomData<I>);

/// Prepared state for [`CheckReplay`].
pub(crate) struct CheckInput<I: Instruments> {
    /// Metered check adapter bound to the active recording kit.
    adapter: Box<dyn CheckPort>,
    /// Front-check requests for the corpus.
    requests: Vec<QueryRequest>,
    /// First declared syntax kind word to locate in each checked query.
    probe_word: String,
    /// Marker retaining `I`.
    _kit: PhantomData<I>,
}

/// Expected oracle rows for [`CheckReplay`].
pub(crate) struct CheckExpected {
    /// Expected `CHECK` rows.
    rows: Vec<String>,
    /// Rule identifiers matching `requests`.
    rule_ids: Vec<String>,
}

/// Per-rule output of checking, summarizing, and locating.
pub(crate) struct CheckOutcome {
    /// Summary collected after check succeeds.
    summary: QuerySummary,
    /// Attribution returned by `locate`.
    attribution: Attribution,
}

impl<I: Instruments + 'static> ReplayCase<I> for CheckReplay<I> {
    const OPERATION: OperationId = OperationId::new("validate.check");
    type Prepared = CheckInput<I>;
    type Expected = CheckExpected;
    type Output<'a>
        = Vec<Result<CheckOutcome, CheckError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        if u64::try_from(inputs.check_requests.len()).ok()
            != Some(capture.operation_count(Self::OPERATION)?)
        {
            return Err(ReplayError::new("check query count differs from capture"));
        }
        let probe_word = inputs
            .kinds
            .0
            .first()
            .and_then(|vocab| vocab.kinds.first())
            .map_or_else(
                || String::from("missing_kind"),
                |word| word.as_ref().to_owned(),
            );
        let rows = expected_lines(capture, "CHECK\t")?;
        Ok(Preparation {
            prepared: CheckInput {
                adapter: Box::new(check_adapter(check_service(), kit)),
                requests: inputs.check_requests,
                probe_word,
                _kit: PhantomData,
            },
            expected: CheckExpected {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .cloned()
            .map(|request| {
                let checked = state.adapter.check(request)?;
                let summary = state.adapter.summary(&checked);
                let attribution = state
                    .adapter
                    .locate(&checked, QueryView::from(state.probe_word.as_str()));
                Ok(CheckOutcome {
                    summary,
                    attribution,
                })
            })
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(outcome) => {
                    let relations = outcome
                        .summary
                        .relations
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    let operators = outcome
                        .summary
                        .operators
                        .iter()
                        .map(|op| format!("{op:?}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let located = match outcome.attribution {
                        Attribution::Located(_) => "located",
                        Attribution::Unlocated => "unlocated",
                    };
                    found.push(format!(
                        "CHECK\t{rule_id}\trelations={relations}\toperators={operators}\tlocated={located}",
                    ));
                }
                Err(error) => found.push(format!("CHECK\t{rule_id}\trefused={error}")),
            }
        }
        matches_rows(checks, "check-summary-and-locate", &expected.rows, &found);
    }
}
