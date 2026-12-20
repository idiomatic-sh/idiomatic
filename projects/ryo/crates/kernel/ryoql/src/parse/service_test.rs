//! Exercise admission of an ordered rule batch and a shared module catalog.
use crate::cases_test as cases;
use crate::cases_test::FRAGMENT;
use crate::cases_test::ROOT;
use crate::parse::interface::ParseServicePort;
use crate::parse::types::RuleProgram;
use crate::parse::types::RulePrograms;
use crate::parse::types::RuleText;
use crate::parse::types::UnreadFragment;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::RefusalMessage;
use crate::ryo_ql_syntax::errors::SyntaxError;
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn ordered_rules_keep_parser_diagnostic_and_skip_missing_text() {
    let kit = Recorder::default();
    let service = crate::parse::factory::new(
        crate::ryo_ql_syntax::factory::new(cases::grammar(kit.clone()), kit.clone()),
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
    ] = answers.0.as_slice()
    else {
        panic!("rule order or variants changed: {answers:?}");
    };
    assert_eq!(root.as_ref().emit.step.0.to_string(), "hits");
    assert!(invalid.as_ref().contains("at byte"));
    assert_eq!(missing.as_ref(), "no query");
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
    let service = crate::parse::factory::new(
        crate::ryo_ql_syntax::factory::new(cases::grammar(kit.clone()), kit.clone()),
        kit.clone(),
    );
    let error = service
        .modules(&cases::catalog(&[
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

#[derive(Debug)]
enum RuleAnswer {
    Hits,
    Missing,
}

impl PartialEq<RuleAnswer> for RulePrograms {
    fn eq(&self, other: &RuleAnswer) -> bool {
        match (self.0.as_slice(), other) {
            ([RuleProgram::Parsed(root)], RuleAnswer::Hits) => {
                root.as_ref().emit.step.0.to_string() == "hits"
            }
            ([RuleProgram::Unread(reason)], RuleAnswer::Missing) => reason.as_ref() == "no query",
            _ => false,
        }
    }
}

fn check(service: &impl ParseServicePort) {
    let valid = cases::catalog(&[]);
    let invalid = cases::catalog(&[("beta", "broken")]);
    let root = RuleText::Written(ROOT.to_owned().into());
    let missing = RuleText::Missing;
    assert_eq!(
        service.modules(&valid),
        Ok(crate::parse::types::ParsedModules::default())
    );
    let refusal = UnreadFragment {
        id: QuerySourceId::from(QueryView::from("beta")),
        error: SyntaxError::Located {
            origin: QueryOrigin {
                source_id: QuerySourceId::from(QueryView::from("beta")),
                span: crate::cases::span(0, 0),
                trace: Vec::new().into(),
            },
            message: RefusalMessage::from(
                "expected an `import`, `param`, `let`, `observe` or `emit` line".to_owned(),
            ),
        },
    };
    assert_eq!(service.modules(&invalid), Err(refusal));
    assert_eq!(service.rules(&[&root]), RuleAnswer::Hits);
    assert_eq!(service.rules(&[&missing]), RuleAnswer::Missing);
}

#[test]
fn admits_and_refuses_documents_through_the_port() {
    check(&super::factory::new(cases::parser(), Off));
}
