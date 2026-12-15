//! Only the output column vector may allocate.
use crate::inputs;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::operators::interface::OperatorsServicePort as _;

#[test]
fn decode_projection_within_output_budget() {
    if !crate::isolated(concat!(
        module_path!(),
        "::decode_projection_within_output_budget"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let retained = crate::live_bytes();
    for (n, columns) in [
        (256_u64, &["file", "span"][..]),
        (
            1024,
            &[
                "id", "file", "span", "kind", "parent", "start", "end", "text",
            ][..],
        ),
    ] {
        let initial = crate::blocks();
        for _ in 0..n {
            let binding = crate::blocks();
            let arguments = ryo_plan::factory::new(Off).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
            let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), Off)).text_ops();
            let service = ryo_plan::factory::new((arguments, parsers, text, Off)).operator_calls();

            assert_eq!(crate::blocks(), binding);
            let (given, lookup, expected) = inputs::projection_of(columns);
            let before = crate::blocks();
            assert_eq!(
                service.build_operator_call(
                    lookup,
                    given.operator,
                    given.arguments,
                    given.written_inputs
                ),
                Ok(expected)
            );
            assert!(
                crate::blocks() - before <= 1,
                "only the output vector may allocate"
            );
        }
        assert!(crate::blocks() > initial);
        assert_eq!(crate::live_bytes(), retained);
    }
}
