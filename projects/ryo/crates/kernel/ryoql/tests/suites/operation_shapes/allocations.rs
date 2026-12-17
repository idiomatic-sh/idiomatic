//! Exercise operation shapes on a checked query fixture.
use crate::support::syntax::builder;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::operation_shapes::interface::OperationShapesServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::operation_shapes::factory::new(builder::operators(Off), Off);
    let program = builder::reader(Off).read(ROOT.into()).expect("root");
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({ service.operators_used(&program) });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 1, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
