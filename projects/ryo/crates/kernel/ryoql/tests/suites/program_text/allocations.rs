//! Exercise program text on a checked query fixture.
use crate::support::syntax::factory;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::program_text::interface::ProgramTextServicePort as _;

const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = factory::grammar(Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({ service.read_program(ROOT.into()).expect("root") });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 45, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
