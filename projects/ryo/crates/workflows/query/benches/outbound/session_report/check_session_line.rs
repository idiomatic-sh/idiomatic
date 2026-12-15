//! Replay the `session_report/check_session_line` outbound adapter across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::table::types::Count;
use std::marker::PhantomData;

/// Prepared state for [`CheckSessionLineReplay`].
pub(crate) struct CheckSessionLineState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `session_report::factory::check_session_line` (`SessionReportOutboundPort::round`).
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
        let fixture = memory::load_corpus(capture)?;
        let expected =
            memory::expected_lines(capture, "query.session_report.check_session_line\t")?;
        Ok(Preparation {
            prepared: CheckSessionLineState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let conn = CheckSessionLineConnection::new();
        let adapter = session_report_factory::check_session_line(conn.clone(), state.kit.clone());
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
        Ok(rendered
            .lines()
            .map(|line| format!("query.session_report.check_session_line\t{line}"))
            .collect())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(
                checks,
                "query.session_report.check_session_line summary",
                expected,
                &rows,
            ),
            Err(err) => checks.check("query.session_report.check_session_line summary", Err(err)),
        }
    }
}
