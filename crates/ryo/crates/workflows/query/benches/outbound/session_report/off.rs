//! Replay the `session_report/off` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::session_report::factory::off as off_report;
use ryo_query::outbound::session_report::interface::SessionReportPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::Count;
use std::marker::PhantomData;

/// Prepared state for [`OffReplay`].
pub(crate) struct OffState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `session_report::factory::off` (`SessionReportPort::round`).
pub(crate) struct OffReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for OffReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.session_report.off");
    type Prepared = OffState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.session_report.off\t")?;
        Ok(Preparation {
            prepared: OffState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = off_report(state.kit.clone());
        let tally = RoundTally {
            calls: Count::from(1_usize),
            requests: Count::from(state.fixture.rules.len()),
            files: Count::from(state.fixture.files.len()),
            ..RoundTally::default()
        };
        adapter.round(&tally);
        Ok(vec![format!(
            "query.session_report.off\trequests={}\tfiles={}",
            usize::from(tally.requests),
            usize::from(tally.files)
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.session_report.off summary", expected, &rows),
            Err(err) => checks.check("query.session_report.off summary", Err(err)),
        }
    }
}
