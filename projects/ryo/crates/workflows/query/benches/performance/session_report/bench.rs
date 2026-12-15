//! `query`'s `session_report` provider variant benchmark comparing `check_session_line`, `node_counters_event`, and `off`.
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort as _;
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_table::table::types::Count;

/// Every session report adapter built by `session_report::factory`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Bounded `CHECK_SESSION live` buffer adapter.
    CheckSessionLine,
    /// Tracing info event adapter.
    NodeCountersEvent,
    /// No-op discard adapter.
    Off,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 3] = [Self::CheckSessionLine, Self::NodeCountersEvent, Self::Off];
}

/// Records one round tally through each `session_report` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn report_round(bencher: Bencher<'_, '_>, variant: Variant) {
    let tally = RoundTally {
        calls: Count::from(1_usize),
        requests: Count::from(4_usize),
        files: Count::from(16_usize),
        ..RoundTally::default()
    };
    match variant {
        Variant::CheckSessionLine => {
            let conn = CheckSessionLineConnection::new();
            let adapter = session_report_factory::check_session_line(conn, InnerOff);
            bencher.bench_local(|| adapter.round(&tally));
        }
        Variant::NodeCountersEvent => {
            let adapter = session_report_factory::node_counters_event(InnerOff);
            bencher.bench_local(|| adapter.round(&tally));
        }
        Variant::Off => {
            let adapter = session_report_factory::off(InnerOff);
            bencher.bench_local(|| adapter.round(&tally));
        }
    }
}
