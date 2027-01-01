//! Replay runner for `idiomatic-sh-ryo-binding-starlark` exercising the canonical `Client::load` boundary.

use ryo_binding_starlark::rules::{Client as _, Entry, ModulePath, Recorder as _, Request, Source};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::str;

/// Replay case exercising `ryo_binding_starlark::rules::Client::load`.
struct LoadClientReplay;

/// Prepared kit and rule request retained across replay samples.
struct PreparedLoadClient {
    /// Replay measurement kit.
    kit: RecordingKit,
    /// Load request evaluated on every sample.
    request: Request,
}

impl ReplayCase<RecordingKit> for LoadClientReplay {
    const OPERATION: OperationId = OperationId::new("sdk.load");
    type Prepared = PreparedLoadClient;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("sample.star")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 sample script: {err}")))?;
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected count: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let request = Request {
            entries: vec![Entry {
                id: "replay/r0".into(),
                path: ModulePath::from("sample.star"),
                source: Source::from(source),
                params: BTreeMap::new(),
            }],
            libraries: BTreeMap::new(),
        };
        Ok(Preparation {
            prepared: PreparedLoadClient { kit, request },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let client = state.kit.clone().build_client();
        match client.load(state.request.clone()) {
            Ok(rules) => rules.len(),
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "rules",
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

fn main() -> Result<(), ReplayError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/small/case.toml");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run::<LoadClientReplay>(&manifest)?;
    suite.finish()
}
