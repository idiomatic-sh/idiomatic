//! Contract proof for `PatternParserServicePort`.

use super::factory;
use super::interface::PatternParserServicePort;
use crate::pattern::types::PatternLibrary;
use crate::query_tokens;
use instrumentation::Off;

/// Shared contract checker verifying both rule and program entry points.
fn check(subject: &impl PatternParserServicePort) {
    let rule = subject
        .parse_rule("match x: ident where x.text = \"ok\"; emit x;".into())
        .expect("parse structural rule");
    assert_eq!(rule.first.emit.as_ref(), "x");
    assert_eq!(rule.first.root.properties.len(), 1_usize);

    let program = subject
        .parse_program(
            "match x: ident; extract names(v = x.text); emit x; compare a in names; emit a;".into(),
        )
        .expect("parse multi-stage program");
    assert_eq!(program.match_clauses.len(), 1_usize);
    assert_eq!(program.extract_clauses.len(), 1_usize);
    assert_eq!(program.compare_clauses.len(), 1_usize);
}

#[test]
fn contract_parses_rules_and_programs() {
    let parser = factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    check(&parser);
}
