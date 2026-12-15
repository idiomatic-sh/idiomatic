//! Original rooting phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::linking::LinkingReplay;
use instrumentation::Instruments;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::{Attribution, CheckError, CheckedQuery};
use std::marker::PhantomData;

/// Replay the authenticated root emit attribution expectation.
pub(crate) struct RootingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for RootingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.rooting");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "rooting")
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
            "root-emit-attribution",
            |query, rows| rows.push(emit_site(query)),
        );
    }
}

/// Attribute all linked step sites while preserving the root emit's own span.
pub(crate) struct AttributionReplay;
impl ReplayCase<RecordingKit> for AttributionReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.root-sites");
    type Prepared = Input<ComponentKit>;
    type Expected = (Vec<String>, Vec<String>);
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = check::primary(
            capture,
            kit.at_point("ryo_ryoql::rooting::service::attribute_root"),
            "linking",
        )?;
        let request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text);
        let prefix = format!("rooting\t{id}\t");
        let emit = crate::fixtures::text(capture, "front.capture")?
            .lines()
            .filter(|row| row.starts_with(&prefix))
            .map(str::to_owned)
            .collect();
        Ok(Preparation {
            prepared: data.prepared,
            expected: (emit, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let row = match actual.as_slice() {
            [Ok(query)] => emit_site(query),
            _ => String::from("expected one admitted root"),
        };
        check::matches_rows(checks, "root-emit-attribution", &expected.0, &[row]);
        LinkingReplay::<ComponentKit>::verify(&expected.1, actual, checks);
    }
}

/// Project one emit location with its owning document and byte range.
fn emit_site(query: &CheckedQuery) -> String {
    match &query.linked.emit_origin {
        Attribution::Located(origin) => format!(
            "rooting\t{}\t{}\t{}\t{}",
            query.source,
            origin.source_id,
            usize::from(origin.span.start),
            usize::from(origin.span.end)
        ),
        Attribution::Unlocated => String::from("missing emit origin"),
    }
}
