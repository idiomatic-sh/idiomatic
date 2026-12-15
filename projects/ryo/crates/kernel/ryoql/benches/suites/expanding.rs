//! Original expanding phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated ordered expanded step names expectation.
pub(crate) struct ExpandingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ExpandingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.expanding");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "expanding")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::check::compare(
            expected,
            actual,
            checks,
            "ordered-expanded-step-names",
            step_names,
        );
    }
}

/// Project the linked names in execution order.
fn step_names(query: &ryo_ryoql::CheckedQuery, rows: &mut Vec<String>) {
    let id = &query.source;
    for step in &query.linked.steps {
        rows.push(format!("expanding\t{id}\t{}", step.name.0));
    }
}

/// Verify the prepared import table and identity range through expanded steps and their origins.
pub(crate) struct RootLinkReplay;
impl ReplayCase<ryo_replay::RecordingKit> for RootLinkReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.root-link");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = super::check::primary(
            capture,
            kit.at_point("ryo_ryoql::expanding::service::prepare_root_link"),
            "linking",
        )?;
        let request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text);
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
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        if let [Ok(query)] = actual.as_slice() {
            step_names(query, &mut rows);
        }
        super::check::matches_rows(checks, "ordered-expanded-step-names", &expected.0, &rows);
        super::linking::LinkingReplay::<ryo_replay::ComponentKit>::verify(
            &expected.1,
            actual,
            checks,
        );
    }
}
