//! Exercise admission of an ordered rule batch and a shared module catalog.
use super::{
    interface::Parse as _,
    service::{ParseService, program, text},
    types::{RuleProgram, RuleText},
};
use crate::{
    DocumentSyntaxService,
    cases::{Environment, FRAGMENT, ROOT, catalog},
};
use instrumentation::recording::Recorder;
#[test]
fn ordered_rules_keep_parser_diagnostic_and_skip_missing_text() {
    let kit = Recorder::default();
    let service = ParseService::new(
        DocumentSyntaxService::<Environment<Recorder>>::new(
            crate::cases::grammar(kit.clone()),
            kit.clone(),
        ),
        kit.clone(),
    );
    let inputs = [
        RuleText::Written(ROOT.to_owned().into()),
        RuleText::Written("broken".to_owned().into()),
        RuleText::Missing,
    ];
    let answers = service.rules(&inputs.iter().collect::<Vec<_>>());
    let [
        RuleProgram::Parsed(root),
        RuleProgram::Unread(invalid),
        RuleProgram::Unread(missing),
    ] = answers.as_slice()
    else {
        panic!("rule order or variants changed: {answers:?}");
    };
    assert_eq!(program(root).emit.step.0.to_string(), "hits");
    assert!(<&str>::from(text(invalid)).contains("at byte"));
    assert_eq!(<&str>::from(text(missing)), "no query");
    let snapshot = kit.snapshot().expect("balanced spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.syntax.read"].calls, 2);
    let admission = &points["ryoql.parse.rules"];
    assert_eq!(admission.calls, 1);
    assert_eq!(
        (admission.counts["rows_in"], admission.counts["rows_out"]),
        (3, 1)
    );
    assert_eq!(
        (admission.outcomes["parsed"], admission.outcomes["unread"]),
        (1, 2)
    );
}
#[test]
fn unread_fragment_refuses_the_catalog_and_retains_its_id_and_offset() {
    let kit = Recorder::default();
    let service = ParseService::new(
        DocumentSyntaxService::<Environment<Recorder>>::new(
            crate::cases::grammar(kit.clone()),
            kit.clone(),
        ),
        kit.clone(),
    );
    let error = service
        .modules(&catalog(&[
            ("alpha", FRAGMENT),
            ("beta", "broken"),
            ("gamma", FRAGMENT),
        ]))
        .expect_err("bad second document");
    assert_eq!(error.id.to_string(), "beta");
    assert_eq!(error.to_string(), format!("module beta: {}", error.error));
    assert!(error.to_string().contains("in query source `beta` at byte"));
    let snapshot = kit.snapshot().expect("balanced spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.syntax.fragment"].calls, 2);
    assert_eq!(points["ryoql.parse.modules"].counts["rows_out"], 0);
}
