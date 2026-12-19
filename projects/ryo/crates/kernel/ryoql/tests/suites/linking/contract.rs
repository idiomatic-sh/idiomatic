//! Exercise linking on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::linking::interface::LinkingServicePort as _;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
#[test]
fn public_contract() {
    let service = ryo_ryoql::linking::factory::new(Off);
    let id = QuerySourceId::from(QueryView::from("sample"));
    let parser = factory::reader(Off);
    let root = parser
        .read(r#"import get from "module"; let hit=get(); emit hit subject file key(file);"#.into())
        .expect("root");
    let answer = {
        service
            .link_call(
                &id,
                &service.resolve_import(&id, &root.imports[0]),
                root.steps[0].span,
                &[],
            )
            .expect("named")
    };
    assert_eq!(answer.target.as_ref(), "module");
    assert_eq!(answer.trace.len(), 2);
}
