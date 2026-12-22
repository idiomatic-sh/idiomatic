//! Compile written patterns against a small closed grammar.
use super::interface::PackCompileServicePort;
use super::schema::ScheduleError;
use instrumentation::Off;
use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _, types::MatchPlan};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::{pattern, query_tokens};

pub(crate) fn lower(source: &str) -> MatchPlan {
    let vocabulary = KindVocabulary {
        language: LanguageName::from(String::from("unit")),
        kinds: ["root", "list", "item", "wrap", "gap", "word", "plus"]
            .map(|name| KindWord::from(name.to_owned()))
            .to_vec(),
        fields: ["", "member", "inner"]
            .map(|name| FieldWord::from(name.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    pattern_plan::factory::new(
        pattern::factory::new(
            query_tokens::factory::new(Off),
            PatternLibrary::default(),
            Off,
        ),
        Off,
    )
    .lower(source.into(), &vocabulary, 5_usize.into())
    .expect("valid shape")
}

#[test]
fn shares_terminals_across_machine_words() {
    check(&super::factory::new(Off));
}
fn check(compiler: &impl PackCompileServicePort) {
    let plans = vec![lower("match n: list { member: item }; emit n;"); 70];
    let program = compiler.compile(&plans).expect("compile pack");
    assert_eq!(program.code.len(), 2);
    assert_eq!(program.code[1].emit.0, [u64::MAX, 63]);
}

#[test]
fn schedules_ancestor_that_requires_future_bytes() {
    let plan = lower("match n: item within nearest a: list where a.source = word; emit n;");
    let program = super::factory::new(Off)
        .compile(&[plan])
        .expect("delayed ancestor");
    assert!(program.code[1].delayed);
}

#[test]
fn invalid_byte_patterns_fail_before_any_visit() {
    for test in [
        r#"n.matches = "[""#,
        r#"n.capture = "abc""#,
        r#"n.capture = "(a)?b""#,
        r#"n.capture = "(a)|(b)""#,
    ] {
        let plan = lower(&format!("match n: token word where {test}; emit n;"));
        assert!(matches!(
            super::factory::new(Off).compile(&[plan]),
            Err(ScheduleError::InvalidExpression)
        ));
    }
}
