//! Exercise rooting on a checked query fixture.
use crate::support::syntax::builder;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::rooting::interface::RootingServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::rooting::factory::new(builder::operators(Off), Off);
    let mut program = builder::reader(Off).read(ROOT.into()).expect("root");
    let id = QuerySourceId::from(QueryView::from("sample"));
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            service.attribute_root(&mut program, &id);
            program.origins.len()
        });
    }
    drop(program);
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 9, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
