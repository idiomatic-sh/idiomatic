//! Object and positional rows both match the declared column order.

use crate::fixtures;
use crate::inputs;
use instrumentation::Off;
use ryo_plan::captures::interface::CapturesServicePort;
use ryo_plan::parsers::interface::ParsersServicePort;

#[test]
fn rows_follow_the_written_header() {
    let arguments = ryo_plan::arguments::factory::new(Off);
    let service = ryo_plan::parsers::factory::new(arguments, Off);
    check(&service);
    let query = include_str!("../../fixtures/lower/django/controls/rows.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(
        fixtures::row_cells(&steps),
        [["module", "first"], ["other", "second"]]
    );
}

fn check(service: &(impl ParsersServicePort + CapturesServicePort)) {
    let (mut given, columns, expected) = inputs::rows();
    assert_eq!(
        service.take_constant_rows(&mut given, &columns),
        Ok(ryo_plan::parsers::types::ConstantRows(expected))
    );
    let (mut mapping, captures) = inputs::captures();
    assert_eq!(
        service.take_capture_texts(&mut mapping),
        Ok(ryo_plan::captures::types::CapturedTexts(captures))
    );
    assert_eq!(
        service.take_capture_texts(&mut mapping),
        Ok(ryo_plan::captures::types::CapturedTexts(Vec::new()))
    );
}
