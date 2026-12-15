//! Replay the `session_report/node_counters_event` outbound adapter across all four corpora.
use crate::fixtures;
use crate::outbound::corpus::memory;
use crate::report_events::Events;
use instrumentation::Instruments;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`NodeCountersEventReplay`].
pub(crate) struct NodeCountersEventState<I> {
    /// Counter values captured at the reporting port.
    tally: RoundTally,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `session_report::factory::node_counters_event` (`SessionReportOutboundPort::round`).
pub(crate) struct NodeCountersEventReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for NodeCountersEventReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.session_report.node_counters_event");
    type Prepared = NodeCountersEventState<I>;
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
        let expected =
            memory::expected_lines(capture, "query.session_report.node_counters_event\t")?;
        Ok(Preparation {
            prepared: NodeCountersEventState { tally, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = session_report_factory::node_counters_event(state.kit.clone());
        let events = Events::default();
        events.observe(|| adapter.round(&state.tally));
        events
            .take()
            .into_iter()
            .map(|event| format!("query.session_report.node_counters_event\t{event}"))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        memory::matches_rows(
            checks,
            "query.session_report.node_counters_event events",
            expected,
            &actual,
        );
    }
}
