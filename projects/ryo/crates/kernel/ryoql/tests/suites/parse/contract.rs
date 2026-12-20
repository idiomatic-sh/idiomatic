//! Public behavior of the caller-selected parser on shipped inputs.
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleSource;
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

fn check(parser: &impl ParseServicePort) {
    let source = QueryModuleSource::try_from(QueryModuleText {
        id: "heads".into(),
        text: include_str!("../../fixtures/check/django/fragments/noqa-heads.ryoql").into(),
    })
    .expect("named module");
    let catalog = QueryModuleCatalog::try_from(Vec::from([source])).expect("distinct module");
    let parsed = parser.modules(&catalog).expect("read fragment");
    let shared = parsed.clone();
    assert!(std::ptr::eq(parsed.as_ref(), shared.as_ref()));
    let fragments = parsed.as_ref();
    assert_eq!(fragments.0.len(), 1);
    let (id, fragment) = fragments.0.first_key_value().expect("heads");
    assert_eq!(id.to_string(), "heads");
    assert_eq!(fragment.result.step.0.to_string(), "heads");

    let rule = RuleText::Written(
        include_str!("../../fixtures/check/django/rule.ryoql")
            .to_owned()
            .into(),
    );
    let results = parser.rules(&[&RuleText::Missing, &rule]);
    let [RuleProgram::Unread(error), RuleProgram::Parsed(root)] = results.0.as_slice() else {
        panic!("unexpected admission order: {results:?}");
    };
    assert_eq!(error.as_ref(), "no query");
    assert_eq!(root.as_ref().emit.step.0.to_string(), "violations");
    assert!(std::ptr::eq(root.as_ref(), root.clone().as_ref()));
}

#[test]
fn admits_original_documents_and_retains_the_callers_recorder() {
    let kit = Recorder::default();
    let parser = ryo_ryoql::factory::new(crate::support::syntax::factory::reader(Off), kit.clone());
    check(&parser);
    let report = kit.snapshot().expect("all admission spans closed");
    let points = &report.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.parse.modules"].calls, 1);
    assert_eq!(points["ryoql.parse.rules"].calls, 1);
    assert_eq!(points["ryoql.parse.rules"].counts["rows_in"], 2);
    assert_eq!(points["ryoql.parse.rules"].counts["rows_out"], 1);
}
