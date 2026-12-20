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
            let arguments = ryo_plan::arguments::factory::new(Off);
            let parsers = ryo_plan::parsers::factory::new(arguments.clone(), Off);
            let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), Off);
            let service = ryo_plan::operators::factory::new(arguments, parsers, text, Off);

            assert_eq!(crate::blocks(), binding);
            let (given, lookup, expected) = inputs::projection_of(columns);
            let before = crate::blocks();
            assert_eq!(
                service.build_operator_call(
                    lookup,
                    given.operator,
                    ryo_plan::arguments::types::LoweredArgs(given.arguments),
                    ryo_operators::operands::types::StepInputs(given.written_inputs)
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
