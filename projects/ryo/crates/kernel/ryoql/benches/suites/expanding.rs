//! Original expanding phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::linking::LinkingReplay;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::QuerySourceId;

/// Replay the authenticated ordered expanded step names expectation.
pub(crate) struct ExpandingReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for ExpandingReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.expanding");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "expanding")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check::compare(
            expected,
            actual,
            checks,
            "ordered-expanded-step-names",
            step_names,
        );
    }
}

/// Project the linked names in execution order.
fn step_names(query: &CheckedQuery, rows: &mut Vec<String>) {
    let id = &query.source;
    for step in &query.linked.steps {
        rows.push(format!("expanding\t{id}\t{}", step.name.0));
    }
}

/// Verify the prepared import table and identity range through expanded steps and their origins.
pub(crate) struct RootLinkReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for RootLinkReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.root-link");
    type Prepared = Input<I>;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = check::primary(capture, kit, "linking")?;
        let request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = <&QuerySourceId>::from(&request.text);
        let prefix = format!("expanding\t{id}\t");
        let names = crate::fixtures::text(capture, "front.capture")?
            .lines()
            .filter(|row| row.starts_with(&prefix))
            .map(str::to_owned)
            .collect();
        Ok(Preparation {
            prepared: data.prepared,
            expected: (names, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        if let [Ok(query)] = actual.as_slice() {
            step_names(query, &mut rows);
        }
        check::matches_rows(checks, "ordered-expanded-step-names", &expected.0, &rows);
        <LinkingReplay as ReplayCase<K, I>>::verify(&expected.1, actual, checks);
    }
}
