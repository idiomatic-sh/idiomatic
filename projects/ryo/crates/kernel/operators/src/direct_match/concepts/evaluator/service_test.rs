//! Unit proofs for `EvaluatorService`.

use super::factory;
use super::interface::EvaluatorServicePort;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_relations::table::types::Count;

fn count_logical_lines(bytes: SourceBytes<'_>) -> Count {
    let mut lines = 0_usize;
    let mut next_allowed = 0_usize;
    if bytes.0.is_empty() {
        return Count(0);
    }
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes.0) {
        if pos < next_allowed {
            continue;
        }
        lines = lines.saturating_add(1);
        next_allowed = if bytes.0.get(pos) == Some(&b'\r') && bytes.0.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
    }
    if matches!(bytes.0.last(), Some(b'\n' | b'\r')) {
        Count(lines)
    } else {
        Count(lines.saturating_add(1))
    }
}

fn check(subject: &impl EvaluatorServicePort) {
    assert_eq!(
        subject.file_guards_hold(&[], &[], "src/sample.src".into()),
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
    assert_eq!(
        count_logical_lines(SourceBytes(b"")).0,
        0,
        "empty file has 0 lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x")).0,
        1,
        "single line without newline"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\n")).0,
        1,
        "single line with trailing LF"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\r\n")).0,
        1,
        "single line with trailing CRLF"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\r")).0,
        1,
        "single line with trailing CR"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\ry")).0,
        2,
        "CR separates two lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"a\nb\n")).0,
        2,
        "two LF lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"a\r\nb\r\nc")).0,
        3,
        "three CRLF lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"\n")).0,
        1,
        "bare LF is one empty line"
    );
}
