//! Structural grammar successes and refusals.
use super::interface::PatternServicePort;
use super::types::PatternLibrary;
use super::types::{
    ElementClass, NodeProperty, PatternAxis, PatternError, PatternHead, Quantifier,
    WrittenSuppression,
};
use crate::query_tokens;
use instrumentation::Off;

#[test]
fn retains_nested_scopes_and_policy_arguments() {
    let parser = super::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::default(),
        Off,
    );
    check(&parser);
}
fn check(parser: &impl PatternServicePort) {
    let source = r#"step peel = "wrap".inner;
        pattern leaf = token "word" | "number";
        match x: node "pair" {
            first left: through(peel)* t: @leaf,
            not exists contains "gap",
            count(right: "item") > 7,
            last has "tail",
            exists after "other"
        } within nearest scope: "container";
        emit x.span suppress policy("group");"#;
    let rule = parser.parse(source.into()).expect("structural grammar");
    assert_eq!(rule.patterns[0].body.class, ElementClass::Token);
    assert!(matches!(&rule.patterns[0].body.head,PatternHead::Kinds(kinds) if kinds.len()==2));
    assert_eq!(rule.first.root.edges.len(), 6);
    assert_eq!(rule.first.root.edges[0].seal, Quantifier::First);
    assert_eq!(rule.first.root.edges[1].seal, Quantifier::Absent);
    assert_eq!(
        rule.first.root.edges[2].seal,
        Quantifier::MoreThan(7_i64.into())
    );
    assert_eq!(rule.first.root.edges[3].seal, Quantifier::Last);
    assert_eq!(rule.first.root.edges[4].axis, PatternAxis::After);
    assert_eq!(rule.first.root.edges[5].axis, PatternAxis::Nearest);
    assert!(
        matches!(rule.first.suppression,WrittenSuppression::Call(call) if call.argument.as_ref()=="group")
    );
}

#[test]
fn property_binding_and_terminal_are_checked() {
    let parser = super::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::default(),
        Off,
    );
    let rule = parser
        .parse(r#"match n: "a" | "b" where n.op = "+" and n.start_line = 2; emit n;"#.into())
        .expect("property");
    assert!(matches!(
        rule.first.root.properties.as_slice(),
        [NodeProperty::Op(_), NodeProperty::StartLine(_)]
    ));
    for source in [
        "match a: node x where b.text = x; emit a;",
        "match a: x {field: }; emit a;",
        "match a: x; emit a; extra",
        "match x: a | ; emit x;",
    ] {
        let fault = parser.parse(source.into()).expect_err("invalid grammar");
        assert!(
            matches!(fault, PatternError::Rule(offset) if usize::from(offset) > 0),
            "{source}"
        );
    }
}

#[test]
fn imported_declarations_are_typed_and_single() {
    let mut library = PatternLibrary::default();
    for (name, text) in [
        ("broken", "pattern leaf = ;"),
        ("items", "pattern leaf = item;"),
        ("path", "step peel = wrap.inner;"),
        ("extra", "pattern leaf = item; step x = a.b;"),
    ] {
        assert!(
            library
                .0
                .insert(name.to_owned().into(), text.to_owned().into())
                .is_none()
        );
    }
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    let source = "import step peel from path; import pattern leaf from items; match n: root {has through(peel)* @leaf}; emit n;";
    let rule = parser.parse(source.into()).expect("linked definitions");
    assert_eq!((rule.steps.len(), rule.patterns.len()), (1, 1));
    for (bad, module, expected) in [
        ("import step leaf from items;", "items", 0_usize),
        ("import pattern other from items;", "items", 8),
        ("import pattern leaf from extra;", "extra", 21),
        ("import pattern leaf from broken;", "broken", 15),
    ] {
        let fault = parser
            .parse(format!("{bad} match n: root; emit n;").as_str().into())
            .expect_err("invalid import");
        assert_eq!(
            fault,
            PatternError::Module(module.to_owned().into(), expected.into())
        );
    }
    let missing = "import pattern leaf from absent";
    assert_eq!(
        parser.parse(format!("{missing}; match n: root; emit n;").as_str().into()),
        Err(PatternError::Rule(missing.len().into()))
    );
}

#[test]
fn imported_comment_policy_is_a_closed_declaration() {
    let mut library = PatternLibrary::default();
    let _old = library.0.insert(
        "marks".to_owned().into(),
        r#"comments("(?P<same>mute)","(?P<name>.+)");"#.to_owned().into(),
    );
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    let rule = parser
        .parse("match x: name; emit x suppress comments(example) from marks;".into())
        .expect("declared policy");
    assert!(
        matches!(rule.first.suppression,WrittenSuppression::Comments {rule,directive,entry} if rule.as_ref()=="example" && directive.as_ref()=="(?P<same>mute)" && entry.as_ref()=="(?P<name>.+)")
    );
    let _error = parser
        .parse("match x: name; emit x suppress comments(example) from missing;".into())
        .expect_err("unknown module");
}
