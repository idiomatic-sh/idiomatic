//! Unit proofs for `EvaluatorService`.

use super::factory;
use super::interface::EvaluatorServicePort;
use crate::direct_match::concepts::flow_reachability;
use instrumentation::Off;
use ryo_language::Flag;

fn check(subject: &impl EvaluatorServicePort) {
    assert_eq!(
        subject.file_guards_hold(&[], &[], "src/lib.rs".into()),
        Flag::Raised
    );
}

#[test]
fn evaluator_accepts_empty_file_guards() {
    let reach = flow_reachability::factory::new(Off);
    let subject = factory::new(reach, Off);
    check(&subject);
}

#[test]
fn count_logical_lines_matches_stage_one_line_start_semantics() {
    use super::service::extent::count_logical_lines;

    assert_eq!(count_logical_lines(b""), 0_u64, "empty file has 0 lines");
    assert_eq!(
        count_logical_lines(b"x"),
        1_u64,
        "single line without newline"
    );
    assert_eq!(
        count_logical_lines(b"x\n"),
        1_u64,
        "single line with trailing LF"
    );
    assert_eq!(
        count_logical_lines(b"x\r\n"),
        1_u64,
        "single line with trailing CRLF"
    );
    assert_eq!(
        count_logical_lines(b"x\r"),
        1_u64,
        "single line with trailing CR"
    );
    assert_eq!(
        count_logical_lines(b"x\ry"),
        2_u64,
        "CR separates two lines"
    );
    assert_eq!(count_logical_lines(b"a\nb\n"), 2_u64, "two LF lines");
    assert_eq!(
        count_logical_lines(b"a\r\nb\r\nc"),
        3_u64,
        "three CRLF lines"
    );
    assert_eq!(
        count_logical_lines(b"\n"),
        1_u64,
        "bare LF is one empty line"
    );
}
