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
        let mut allocated = 0_u64;
        for _ in 0..n {
            let binding = crate::blocks();
            let arguments = ryo_plan::factory::new(Off).arguments();
            let service = ryo_plan::factory::new((arguments, Off)).parsers();

            assert_eq!(crate::blocks(), binding);
            let (mut given, columns, expected) = inputs::rows();
            let before = crate::blocks();
            assert_eq!(
                service.take_constant_rows(&mut given, &columns),
                Ok(expected)
            );
            allocated += crate::blocks() - before;
            let (mut mapping, captures) = inputs::captures();
            let prior = crate::blocks();
            assert_eq!(service.take_capture_texts(&mut mapping), Ok(captures));
            assert_eq!(service.take_capture_texts(&mut mapping), Ok(Vec::new()));
            allocated += crate::blocks() - prior;
        }
        assert!(crate::blocks() > initial);
        assert!(
            allocated <= 6 * n,
            "{allocated} allocations for {n} decodes"
        );
        assert_eq!(crate::live_bytes(), retained);
    }
}
