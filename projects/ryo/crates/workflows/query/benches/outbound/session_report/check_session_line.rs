//! Replay the `session_report/check_session_line` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::session_report::factory::{
    CheckSessionLineConnection, check_session_line,
};
use ryo_query::outbound::session_report::interface::SessionReportPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::Count;
use std::marker::PhantomData;

/// Prepared state for [`CheckSessionLineReplay`].
pub(crate) struct CheckSessionLineState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `session_report::factory::check_session_line` (`SessionReportPort::round`).
pub(crate) struct CheckSessionLineReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for CheckSessionLineReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.session_report.check_session_line");
    type Prepared = CheckSessionLineState<I>;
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
        let expected = expected_lines(capture, "query.session_report.check_session_line\t")?;
        Ok(Preparation {
            prepared: CheckSessionLineState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let conn = CheckSessionLineConnection::new();
        let adapter = check_session_line(conn.clone(), state.kit.clone());
        let tally = RoundTally {
            calls: Count::from(1_usize),
            requests: Count::from(state.fixture.rules.len()),
            files: Count::from(state.fixture.files.len()),
            ..RoundTally::default()
        };
        adapter.round(&tally);
        let mut buf = Vec::new();
        conn.write(&mut buf)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let rendered = String::from_utf8(buf).map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(vec![format!(
            "query.session_report.check_session_line\tlines={}\thas_live={}",
            rendered.lines().count(),
            rendered.contains("CHECK_SESSION live")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(
                checks,
                "query.session_report.check_session_line summary",
                expected,
                &rows,
            ),
            Err(err) => checks.check("query.session_report.check_session_line summary", Err(err)),
        }
    }
}
