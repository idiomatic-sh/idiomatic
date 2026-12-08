//! Reproduce the original unlocated parser refusal by truncating the captured E902 assignment.
use super::check::Environment;
use crate::fixtures::text;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Syntax as _, SyntaxError, SyntaxService, WrittenProgram};
use std::marker::PhantomData;
/// Truncated root and parser with instrumentation retained before timing.
pub(crate) struct Truncated<I: Instruments> {
    /// Actual root reader.
    parser: SyntaxService<Environment<I>>,
    /// The original prefix through the first equals sign.
    source: String,
}
/// Replay the authenticated truncated-statement error.
pub(crate) struct ProgramTextReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ProgramTextReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.program_text");
    type Prepared = Truncated<I>;
    type Expected = String;
    type Output<'a> = Result<WrittenProgram, SyntaxError>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut requests = crate::fixtures::documents(capture)?;
        let control = requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ryoql::syntax::service::root_id(&control.text).to_string();
        let whole = <&str>::from(ryo_ryoql::syntax::service::root(&control.text));
        let (start, _) = whole
            .split_once('=')
            .ok_or_else(|| ReplayError::new("missing first control assignment"))?;
        let prefix = format!("program_text\t{control_id}\t");
        let expected = text(capture, "front.capture")?
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .ok_or_else(|| ReplayError::new("missing original program text refusal"))?
            .to_owned();
        Ok(Preparation {
            prepared: Truncated {
                parser: SyntaxService::new(kit),
                source: format!("{start}="),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.parser.read(state.source.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let got = actual.map_or_else(
            |error| error.to_string(),
            |_| String::from("unexpectedly parsed"),
        );
        checks.check(
            "truncated-captured-statement",
            if &got == expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, observed {got}"
                )))
            },
        );
    }
}
