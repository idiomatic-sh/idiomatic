//! Replay the `session_report/off` outbound adapter across all four corpora.
use crate::fixtures;
use crate::outbound::corpus::memory;
use crate::report_events::Events;
use instrumentation::Instruments;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`OffReplay`].
pub(crate) struct OffState<I> {
    /// Counter values captured at the reporting port.
    tally: RoundTally,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `session_report::factory::off` (`SessionReportOutboundPort::round`).
pub(crate) struct OffReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for OffReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.session_report.off");
    type Prepared = OffState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Vec<String>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let tally = fixtures::captured_round(capture)?;
        let expected = memory::expected_lines(capture, "query.session_report.off\t")?;
        Ok(Preparation {
            prepared: OffState { tally, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = session_report_factory::off(state.kit.clone());
        let events = Events::default();
        events.observe(|| adapter.round(&state.tally));
        vec![format!(
            "query.session_report.off\tevents={}",
            events.take().len()
        )]
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        memory::matches_rows(checks, "query.session_report.off events", expected, &actual);
    }
}
