//! Borrow names directly when testing whether arguments are present.
use crate::inputs;
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::arguments::interface::ArgumentsServicePort as _;
use ryo_plan::arguments::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use ryo_plan::deduplication::interface::DeduplicationServicePort as _;

#[test]
fn repeated_argument_lookup_borrows_existing_names() {
    if !crate::isolated(concat!(
        module_path!(),
        "::repeated_argument_lookup_borrows_existing_names"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let reader = ryo_plan::factory::new(Off).arguments();
    let initial = crate::blocks();
    let args = GivenArgs {
        operator: OperatorSpelling("project"),
        arguments: vec![LoweredArg {
            name: ArgKey(String::from("from")),
            value: LoweredArgValue::Step(1_usize.into()),
        }],
        written_inputs: vec![1_usize.into()],
    };
    let before = crate::blocks();
    assert!(before > initial);
    let retained = crate::live_bytes();
    for _ in 0_usize..1024 {
        assert_eq!(
            reader.has_arg(std::hint::black_box(&args), ArgKeyRef("from")),
            GivenArgPresence::Present
        );
        assert_eq!(
            reader.has_arg(std::hint::black_box(&args), ArgKeyRef("columns")),
            GivenArgPresence::Absent
        );
    }
    assert_eq!(crate::blocks(), before);
    assert_eq!(crate::live_bytes(), retained);
}

#[test]
fn deduplication_borrows_survivors_in_one_vector() {
    if !crate::isolated(concat!(
        module_path!(),
        "::deduplication_borrows_survivors_in_one_vector"
    )) {
        return;
    }
    let written = inputs::projection_arguments(include_str!(
        "../../fixtures/lower/django/controls/repeated.ryoql"
    ));
    let reader = ryo_plan::factory::new(Off).arguments();
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    let iterations = 256_u64;
    for _ in 0..iterations {
        let kept = reader.deduplicate_args(&written);
        assert_eq!(kept, [&written[2], &written[1]]);
    }
    assert_eq!(crate::blocks() - before, iterations);
    assert_eq!(crate::live_bytes(), retained);
}
