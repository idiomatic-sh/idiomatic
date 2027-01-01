//! Replay workload exercising `ScheduleService` through multi-rule LPT batch loading.

use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{Request, ScriptEntry, ScriptFile, Source};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;

/// Replay `ScheduleService` LPT planning and deterministic collection.
pub(crate) struct ScheduleReplay;

/// Prepared state for one `ScheduleReplay` sample.
pub(crate) struct SchedulePrepared<S> {
    /// Bound Starlark loader.
    loader: S,
    /// Prepared request.
    request: Request,
}

/// Expected number of scheduled rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScheduleAnswer(usize);

impl<S: BindingServicePort + 'static> ReplayCase<RecordingKit, S> for ScheduleReplay {
    const OPERATION: OperationId = OperationId::new("starlark.schedule");
    type Prepared = SchedulePrepared<S>;
    type Expected = ScheduleAnswer;
    type Output<'a> = Result<ScheduleAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("sample.star")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: SchedulePrepared {
                loader: kit,
                request: Request {
                    entries: vec![ScriptEntry {
                        id: "sched/r0".into(),
                        path: ScriptFile::from("rules/sample.star"),
                        source: Source::from(source),
                        params: BTreeMap::new(),
                    }],
                    libraries: BTreeMap::new(),
                },
            },
            expected: ScheduleAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let rules = state
            .loader
            .load(state.request.clone())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(ScheduleAnswer(rules.0.len()))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "rules",
            actual.and_then(|got| {
                if &got == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {}, got {}",
                        expected.0, got.0
                    )))
                }
            }),
        );
    }
}

impl Counterexample<ScheduleReplay> for ScheduleAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 = self.0.wrapping_add(1_usize);
        Ok(())
    }
}
