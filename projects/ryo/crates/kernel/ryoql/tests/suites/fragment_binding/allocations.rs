//! Exercise binding on a checked query fixture.
use crate::support::syntax::builder;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::fragment_binding::interface::FragmentBindingServicePort as _;
use ryo_ryoql::fragment_binding::types::BoundArguments;
use ryo_ryoql::fragment_binding::types::CallSite;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::fragment_binding::factory::new(Off);
    let id = QuerySourceId::from(QueryView::from("sample"));
    let parser = builder::reader(Off);
    let root = parser
        .read(r#"import get from "module"; let hit=get(); emit hit subject file key(file);"#.into())
        .expect("root");
    let Expression::Call(call) = &root.steps[0].expression else {
        panic!("call")
    };
    let fragment = parser
        .read_fragment(
            &id,
            r#"output relation<file:file>; let rows=select file from "function"; return rows;"#
                .into(),
        )
        .expect("fragment");
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            service
                .bind_arguments(
                    &[],
                    CallSite {
                        source: &id,
                        trace: &[],
                    },
                    &fragment,
                    call,
                    &[],
                    &BoundArguments::default(),
                )
                .expect("bind")
        });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated == 0, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
