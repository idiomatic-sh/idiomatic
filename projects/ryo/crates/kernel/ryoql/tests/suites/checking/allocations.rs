//! Exercise checking on a checked query fixture.
use crate::support::syntax::factory;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::checking::interface::CheckingServicePort as _;
use ryo_ryoql::checking::types::ImportGraph;
use ryo_ryoql::program::types::FragmentPrograms;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::checking::factory::new(Off);
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    let program = factory::reader(Off).read(ROOT.into()).expect("root");
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            service
                .fragments_checked(
                    &request.text,
                    &program,
                    &FragmentPrograms::default(),
                    ImportGraph::default(),
                )
                .expect("valid")
        });
    }
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 5, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
