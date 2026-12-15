//! Output names move from the caller without copying.
use crate::inputs;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::text_ops::interface::TextOpsServicePort as _;

#[test]
fn decode_bounds_within_output_budget() {
    if !crate::isolated(concat!(
        module_path!(),
        "::decode_bounds_within_output_budget"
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
            let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
            let service = ryo_plan::factory::new((arguments, parsers, Off)).text_ops();

            assert_eq!(crate::blocks(), binding);
            let (mut given, operator, expected) = inputs::bounds();
            let before = crate::blocks();
            assert_eq!(
                service.build_text_and_tree_call(&mut given, operator),
                Ok(expected)
            );
            assert_eq!(given.arguments.len(), 0);
            allocated += crate::blocks() - before;
        }
        assert!(crate::blocks() > initial);
        assert_eq!(allocated, 0);
        assert_eq!(crate::live_bytes(), retained);
    }
}
