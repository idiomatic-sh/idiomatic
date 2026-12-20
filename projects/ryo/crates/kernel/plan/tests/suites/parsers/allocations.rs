//! One table, two cell vectors, two object-field copies and one capture vector.
use crate::inputs;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::captures::interface::CapturesServicePort as _;
use ryo_plan::parsers::interface::ParsersServicePort as _;

#[test]
fn decode_rows_within_output_budget() {
    if !crate::isolated(concat!(
        module_path!(),
        "::decode_rows_within_output_budget"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let retained = crate::live_bytes();
    for n in [256_u64, 1024] {
        let initial = crate::blocks();
        for _ in 0..n {
            let binding = crate::blocks();
            let arguments = ryo_plan::arguments::factory::new(Off);
            let service = ryo_plan::parsers::factory::new(arguments, Off);

            assert_eq!(crate::blocks(), binding);
            let (mut given, columns, expected) = inputs::rows();
            let before = crate::blocks();
            assert_eq!(
                service.take_constant_rows(&mut given, &columns),
                Ok(ryo_plan::parsers::types::ConstantRows(expected))
            );
            assert!(
                crate::blocks() - before <= 5,
                "row decoding exceeded the output budget"
            );
            let (mut mapping, captures) = inputs::captures();
            let prior = crate::blocks();
            assert_eq!(
                service.take_capture_texts(&mut mapping),
                Ok(ryo_plan::captures::types::CapturedTexts(captures))
            );
            assert_eq!(
                service.take_capture_texts(&mut mapping),
                Ok(ryo_plan::captures::types::CapturedTexts(Vec::new()))
            );
            assert!(
                crate::blocks() - prior <= 1,
                "only the capture vector may allocate"
            );
        }
        assert!(crate::blocks() > initial);
        assert_eq!(crate::live_bytes(), retained);
    }
}
