//! Contract, bounded-buffer, and formatter proofs for `SessionReportCheckSessionLineAdapter`.
use super::constants::TALLY_BUFFER;
use super::types::TallyBuffer;
use crate::outbound::session_report::fixtures::fake::NoopInstruments;
use crate::outbound::session_report::interface::SessionReportOutboundPort as _;
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use instrumentation::recording::Recorder;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

#[test]
fn passes_contract() {
    let adapter = super::factory::new(NoopInstruments);
    crate::outbound::session_report::fixtures::contract::check(&adapter);
}

#[test]
fn tally_buffer_enforces_bound_and_formats_expected_lines() {
    let fresh = TallyBuffer::default();
    assert!(
        fresh.history.lock().expect("lock TallyBuffer").is_empty(),
        "fresh TallyBuffer starts empty"
    );

    let recorder = Recorder::default();
    let adapter = super::factory::new(recorder.clone());

    let total_rounds = TALLY_BUFFER + 10_usize;
    for round_index in 0_usize..total_rounds {
        let mut reasons = BTreeMap::new();
        if round_index == 0_usize {
            let _: Option<Count> = reasons.insert(
                SessionFailureReason::from(String::from("early\nline\tbreak\rerror")),
                Count::from(1_usize),
            );
        }
        if round_index == total_rounds - 1_usize {
            let _: Option<Count> = reasons.insert(
                SessionFailureReason::from(String::from("permission denied")),
                Count::from(2_usize),
            );
        }
        adapter.round(&RoundTally {
            calls: Count::from(2_usize),
            requests: Count::from(3_usize),
            programs: Count::from(4_usize),
            bindings: Count::from(5_usize),
            sources: Count::from(6_usize),
            reads: Count::from(7_usize),
            files: Count::from(8_usize),
            skipped: Count::from(1_usize),
            evaluated: Count::from(9_usize),
            productive: Count::from(2_usize),
            refused_files: Count::from(1_usize),
            refused: Count::from(2_usize),
            bound_proofs: Count::from(7_usize),
            literal_positions: Count::from(11_usize),
            distinct_pairs: Count::from(12_usize),
            certified: Count::from(3_usize),
            empty: Count::from(4_usize),
            requirement_programs: Count::from(13_usize),
            requirement_bindings: Count::from(14_usize),
            visit_projects: Count::from(15_usize),
            reused_binding_entries: Count::from(16_usize),
            bulk_screen_files: Count::from(17_usize),
            reasons,
            ..RoundTally::default()
        });
    }

    let text =
        Option::<crate::outbound::session_report::types::SessionReportText>::from(adapter.report())
            .expect("check_session_line adapter returns formatted report");
    let expected = format!(
        "UNANSWERED\t1\tearly line break error\n\
         UNANSWERED\t2\tpermission denied\n\
         ADMISSION_EPOCH reused_binding_entries=16\n\
         TM_ROUND_COUNTS epochs={total_rounds} bulk_screen_files=17\n\
         CHECK_SESSION live calls={} requests={} failed_calls={} programs=4 bindings=5 sources=6 \
         reads=7 parses=8 distinct_pairs=12 skipped=1 evaluated=9 productive=2 empty=4 refused=1 \
         prep=0.000000 read_parse=0.000000 first=0.000000 second=0.000000 project=0.000000 \
         assembly=0.000000 admission=0.000000 bound_proofs=7 literal_positions=11 \
         certified_pairs=3 requirement_programs=13 requirement_bindings=14 visit_projects=15\n",
        total_rounds * 2,
        total_rounds * 3,
        total_rounds * 2,
    );
    assert_eq!(
        text.as_ref(),
        expected,
        "all cumulative totals and last-round fields"
    );
    assert_eq!(
        Option::<crate::outbound::session_report::types::SessionReportText>::from(adapter.report())
            .expect("repeated report retains tallies")
            .as_ref(),
        expected,
        "repeated report calls must retain all tallies"
    );

    let snapshot = recorder.snapshot().expect("balanced spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("session_report.round")),
        "recorder must capture session_report.round"
    );
}
