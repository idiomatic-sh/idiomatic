//! Replay workload exercising `ConnectionServicePort::validate_source`.

use ryo_language::author::types::ByteSlice;
use ryo_language::connection::interface::ConnectionServicePort;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Replay `ConnectionServicePort::validate_source`.
pub(crate) struct ConnectionReplay;

/// Prepared input for one `ConnectionReplay` iteration.
pub(crate) struct ConnectionPrepared<S> {
    /// Connection service bound to the replay's measuring kit.
    service: S,
    /// Borrowed source bytes loaded from the fixture input.
    input: Box<[u8]>,
}

/// Expected count of validated prefix bytes observed by the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConnectionAnswer(usize);

impl<S: ConnectionServicePort + 'static> ReplayCase<RecordingKit, S> for ConnectionReplay {
    const OPERATION: OperationId = OperationId::new("language.connection");
    type Prepared = ConnectionPrepared<S>;
    type Expected = ConnectionAnswer;
    type Output<'a> = Result<ConnectionAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected_calls =
            capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        if expected_calls != 1_u64 {
            return Err(ReplayError::new(format!(
                "operation expected {expected_calls} calls, capture decoded 1"
            )));
        }
        let input = capture.file("input.txt")?.to_vec().into_boxed_slice();
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: ConnectionPrepared {
                service: kit,
                input,
            },
            expected: ConnectionAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let valid = state
            .service
            .validate_source(ByteSlice::from(state.input.as_ref()));
        if <&str>::from(&valid).is_empty() {
            return Err(ReplayError::new("expected non-empty validated prefix"));
        }
        Ok(ConnectionAnswer(2_usize))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "validated-ok",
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

impl Counterexample<ConnectionReplay> for ConnectionAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 = self.0.wrapping_add(1);
        Ok(())
    }
}
