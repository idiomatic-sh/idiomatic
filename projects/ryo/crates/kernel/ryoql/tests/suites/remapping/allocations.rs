//! Exercise remapping on a checked query fixture.
use crate::support::syntax::factory;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::expanding::types::StepIdentityMap;
use ryo_ryoql::fragment_binding::types::Bindings;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::remapping::interface::RemappingServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::remapping::factory::new(Off);
    let id = QuerySourceId::from(QueryView::from("sample"));
    let mut program = factory::reader(Off).read(ROOT.into()).expect("root");
    let Expression::Select(select) = &mut program.steps[0].expression else {
        panic!("select")
    };
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            service
                .remap_select(
                    select,
                    &StepIdentityMap::default(),
                    &Bindings::default(),
                    &Bindings::default(),
                    &id,
                    &[],
                )
                .expect("no references");
            select.filters.len()
        });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated == 0, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
