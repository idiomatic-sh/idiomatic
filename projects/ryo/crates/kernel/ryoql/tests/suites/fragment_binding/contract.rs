//! Exercise binding on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::fragment_binding::interface::FragmentBindingServicePort as _;
use ryo_ryoql::fragment_binding::types::BoundArguments;
use ryo_ryoql::fragment_binding::types::CallSite;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
#[test]
fn public_contract() {
    let service = ryo_ryoql::fragment_binding::factory::new(Off);
    let id = QuerySourceId::from(QueryView::from("sample"));
    let parser = factory::reader(Off);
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
    let answer = {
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
    };
    assert!(answer.inputs.0.is_empty());
    assert!(answer.parameters.0.is_empty());
}
