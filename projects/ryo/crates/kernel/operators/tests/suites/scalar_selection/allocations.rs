//! Repeated predicate and writer selection uses no heap storage.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::compare::types::Function;
use ryo_operators::scalar_selection::factory;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort as _;

#[test]
fn selection_preserves_scalar_identities_without_allocations() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selection_preserves_scalar_identities_without_allocations"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let service = factory::new(Off);
    let before = HeapStats::get();
    for _ in 0_u32..64 {
        for function in [
            Function::Camel,
            Function::Concat,
            Function::EndsWith,
            Function::FloatTextGreaterOrEqual,
            Function::GlobAny,
            Function::IntegerSuccessor,
            Function::Kebab,
            Function::Lower,
            Function::Matches,
            Function::NaturalLess,
            Function::NumericGreaterOrEqual,
            Function::Pascal,
            Function::Snake,
            Function::StartsWith,
        ] {
            assert_eq!(
                std::hint::black_box(service.select(std::hint::black_box(function))),
                function
            );
        }
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
