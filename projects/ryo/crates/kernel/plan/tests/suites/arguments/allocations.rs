//! Borrow names directly when testing whether arguments are present.
use dhat::Profiler;
use instrumentation::Off;
use ryo_plan::arguments::interface::ArgumentsServicePort as _;
use ryo_plan::arguments::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};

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
