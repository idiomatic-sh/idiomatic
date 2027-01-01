//! Replay case measuring `ValidationService::validate` across realistic multi-entry requests.

use ryo_bindings::binding::types::{
    ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use ryo_bindings::validation::interface::ValidationServicePort as _;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::str;

/// Replay case executing `ValidationService::validate`.
pub(crate) struct ValidationReplay;

/// Prepared request and kit retained across replay iterations.
pub(crate) struct PreparedValidation {
    /// Measurement kit bound to the service.
    kit: RecordingKit,
    /// Validated request reused on each sample.
    request: Request,
}

impl ReplayCase<RecordingKit> for ValidationReplay {
    const OPERATION: OperationId = OperationId::new("validation.validate");
    type Prepared = PreparedValidation;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = str::from_utf8(capture.file("input.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 input: {err}")))?;
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 answer: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let entries: Vec<ScriptEntry> = input
            .lines()
            .filter(|line| !line.trim().is_empty())
            .enumerate()
            .map(|(idx, line)| ScriptEntry {
                id: format!("replay/{line}").into(),
                path: ScriptFile::from(format!("rules/r{idx}.star")),
                source: Source::from("QUERY = query(select.ast(\"ident\"))"),
                params: BTreeMap::from([(ParamKey::from("name"), ParamValue::from(line))]),
            })
            .collect();
        let request = Request {
            entries,
            libraries: BTreeMap::new(),
        };
        Ok(Preparation {
            prepared: PreparedValidation { kit, request },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let service = ryo_bindings::factory::new(
            state
                .kit
                .at_point("ryo_bindings::validation::service::ValidationService.validate"),
        );
        match service.validate(&state.request) {
            Ok(()) => state.request.entries.len(),
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "validated",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

/// Run the validation replay suite against `manifest`.
///
/// # Errors
/// Returns [`ReplayError`] when fixture loading or replay verification fails.
pub(crate) fn run(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run::<ValidationReplay>(manifest)
}
