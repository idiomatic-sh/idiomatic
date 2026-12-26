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
    let parser = crate::factory::new(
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
    let parser = crate::factory::new(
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
        matches!(rule.first.suppression,WrittenSuppression::Comments {rules,directive,entry} if rules.len()==1 && rules[0].as_ref()=="example" && directive.as_ref()=="(?P<same>mute)" && entry.as_ref()=="(?P<name>.+)")
    );
    let _error = parser
        .parse("match x: name; emit x suppress comments(example) from missing;".into())
        .expect_err("unknown module");
}

#[test]
fn keyed_sibling_by_parses_only_on_after_and_before() {
    let parser = super::factory::new(query_tokens::factory::new(Off), PatternLibrary::default(), Off);
    let ok = parser
        .parse("match p2: prop { last after p1: prop by static_name }; emit p2;".into())
        .expect("after by static_name");
    assert!(matches!(
        &ok.first.root.edges[0].key,
        super::types::EdgeKeySpec::By(prop) if prop.as_ref() == "static_name"
    ));
    let before_ok = parser
        .parse("match p1: prop { first before prop by text }; emit p1;".into())
        .expect("before by text");
    assert!(matches!(
        &before_ok.first.root.edges[0].key,
        super::types::EdgeKeySpec::By(prop) if prop.as_ref() == "text"
    ));
    let bad = parser
        .parse("match p: obj { has c: prop by static_name }; emit p;".into())
        .expect_err("by is invalid on non-sibling axes");
    assert!(matches!(bad, PatternError::Rule(_)));
}

#[test]
fn const_aliases_parse_locally_and_from_imports() {
    let mut library = PatternLibrary::default();
    assert!(
        library
            .0
            .insert(
                "pkg/frag".to_owned().into(),
                r#"const IMMUTABLE = ["int", "str", "float", "bool",];"#.to_owned().into(),
            )
            .is_none()
    );
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    let src = r#"
        const OPS = ["+", "-"];
        import const IMMUTABLE from "pkg/frag";
        match c: call {
            has a: name where a.qualified_name in @IMMUTABLE and a.text not in @IMMUTABLE
        } where c.op in @OPS and c.file glob @IMMUTABLE and (c.qualified_name not in @IMMUTABLE or c.file not glob @IMMUTABLE);
        emit c;
    "#;
    let rule = parser.parse(src.into()).expect("const aliases");
    assert_eq!(rule.consts.len(), 2);
    assert!(matches!(&rule.consts[0].value, super::types::ConstValue::Words(w) if w.len() == 2));
    assert!(matches!(&rule.consts[1].value, super::types::ConstValue::Words(w) if w.len() == 4));
    for bad in [
        "const EMPTY = []; match x: a; emit x;",
        "const REF = @OTHER; match x: a; emit x;",
        r#"import const WRONG from "pkg/frag"; match x: a; emit x;"#,
        r#"import pattern IMMUTABLE from "pkg/frag"; match x: a; emit x;"#,
    ] {
        let fault = parser.parse(bad.into()).expect_err("invalid const");
        assert!(matches!(fault, PatternError::Rule(_) | PatternError::Module(..)));
    }
}

#[test]
fn disjunctive_pattern_bodies_and_inline_edge_alternatives_parse() {
    let mut library = PatternLibrary::default();
    assert!(
        library
            .0
            .insert(
                "frag".to_owned().into(),
                r#"pattern target = call { func: x: name where x.text = "eval" } | attr { name: x: name where x.text = "exec" };"#
                    .to_owned()
                    .into(),
            )
            .is_none()
    );
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    let rule = parser
        .parse(
            r#"
            import pattern target from "frag";
            pattern mixed = token a | node b | @target;
            pattern plain = token "word" | "number";
            match c: call { arg: a: name } | { callee: a: name };
            emit a;
            "#
            .into(),
        )
        .expect("disjunctive pattern and inline edges");
    assert_eq!(rule.patterns[0].alternatives.len(), 1);
    assert_eq!(rule.patterns[1].alternatives.len(), 2);
    assert_eq!(rule.patterns[2].alternatives.len(), 0);
    assert_eq!(rule.first.root.edge_alternatives.len(), 1);
    let bad = parser
        .parse("pattern broken = a { has b } | ; match x: a; emit x;".into())
        .expect_err("trailing bar");
    assert!(matches!(bad, PatternError::Rule(_)));
}

#[test]
fn contains_self_parses_standalone_and_field_rooted() {
    let parser = super::factory::new(query_tokens::factory::new(Off), PatternLibrary::default(), Off);
    let rule = parser
        .parse(
            "match f: func { body: contains_self outside(scope | fn_def) r: return, not exists contains_self outside(scope) throw }; emit r;"
                .into(),
        )
        .expect("contains_self");
    assert!(matches!(
        &rule.first.root.edges[0].axis,
        PatternAxis::FieldContainsSelf(field) if field.as_ref() == "body"
    ));
    assert_eq!(rule.first.root.edges[1].axis, PatternAxis::ContainsSelf);
    assert_eq!(rule.first.root.edges[1].seal, Quantifier::Absent);
}

#[test]
fn multi_branch_unfielded_and_predicated_steps_parse() {
    let mut library = PatternLibrary::default();
    assert!(
        library
            .0
            .insert(
                "peel".to_owned().into(),
                r#"step peel = "pointer-type"._ | "generic-type".type | w: "binary-expr".left where w.op = "|";"#.to_owned().into(),
            )
            .is_none()
    );
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    let rule = parser
        .parse(
            r#"import step peel from "peel"; match m: decl { type: through(peel)* t: ident }; emit t;"#.into(),
        )
        .expect("multi-branch step");
    assert_eq!(
        rule.steps[0].first_branch.field,
        super::types::WrittenWrapperField::Any
    );
    assert_eq!(rule.steps[0].alternatives.len(), 2);
    assert_eq!(rule.steps[0].alternatives[1].properties.len(), 1);
    for bad in [
        r#"step bad = "binary-expr".left where w.op = "|"; match x: a; emit x;"#,
        r#"step bad = w: "binary-expr".left where other.op = "|"; match x: a; emit x;"#,
    ] {
        let fault = parser.parse(bad.into()).expect_err("invalid step guard");
        assert!(matches!(fault, PatternError::Rule(_)));
    }
}

#[test]
fn inline_where_regex_matches_and_excludes_parse_in_not_exists() {
    let parser = super::factory::new(query_tokens::factory::new(Off), PatternLibrary::default(), Off);
    let rule = parser
        .parse(
            r#"
            match o: obj {
                not exists has p: prop where p.static_name matches "^4[0-9]{2}$" and p.static_name excludes "^49",
                not exists has t: token ident where t.text matches "^_" and t.source excludes "^__"
            };
            emit o;
            "#
            .into(),
        )
        .expect("inline regex in not exists");
    assert_eq!(rule.first.root.edges[0].target.properties.len(), 2);
    assert_eq!(rule.first.root.edges[1].target.properties.len(), 2);
    let bad = parser
        .parse("match o: obj { not exists has p: prop where p.static_name matches 400 }; emit o;".into())
        .expect_err("numeric rhs for matches");
    assert!(matches!(bad, PatternError::Rule(_)));
}

#[test]
fn scalar_transforms_file_stream_calls_and_inline_joins_parse() {
    let parser = super::factory::new(query_tokens::factory::new(Off), PatternLibrary::default(), Off);
    let rule = parser
        .parse(
            r#"
            match a: assign {
                target: t: name,
                not exists value: contains r: name where r.static_name = t.static_name and r.start > a.start
            } where lower(t.static_name) = "foo"
              and natural_key(t.static_name) < natural_key("item10")
              and max(lower(t.static_name)) = "foo"
              and (first_in_file(t.text) = t.text or prev_in_file(t.text) = t.text)
              and prior_count_in_file(t.text) >= 0
              and count_in_file(t.text) > 0;
            emit a;
            "#
            .into(),
        )
        .expect("wave b syntax");
    assert_eq!(rule.first.conditions.len(), 5);
    assert_eq!(rule.first.or_groups.len(), 1);
    let nested_props = &rule.first.root.edges[1].target.edges[0].target.properties;
    assert_eq!(nested_props.len(), 2);
    assert!(matches!(
        &nested_props[0],
        NodeProperty::Join {
            self_prop,
            operator,
            other,
            other_prop,
        } if self_prop.as_ref() == "static_name"
            && operator.as_ref() == "="
            && other.as_ref() == "t"
            && other_prop.as_ref() == "static_name"
    ));
    assert!(matches!(
        &nested_props[1],
        NodeProperty::Join {
            self_prop,
            operator,
            other,
            other_prop,
        } if self_prop.as_ref() == "start"
            && operator.as_ref() == ">"
            && other.as_ref() == "a"
            && other_prop.as_ref() == "start"
    ));
}

#[test]
fn wave_c_syntax_parses_and_rejects_invalid_forms() {
    let mut library = PatternLibrary::default();
    assert!(
        library
            .0
            .insert(
                "pkg/tuples".to_owned().into(),
                r#"const PAIRS = [("img", "align"), ("td", "width",)];"#.to_owned().into(),
            )
            .is_none()
    );
    let parser = super::factory::new(query_tokens::factory::new(Off), library, Off);
    // C1: spatial line containment & line prev/next navigation
    let c1 = parser
        .parse(
            r#"match l: line outside("fenced-code-block", "indented-code-block") { prev p: line where p.text = "" } where l.text matches " +$"; emit l;"#
                .into(),
        )
        .expect("c1 line outside + prev");
    assert!(matches!(
        &c1.first.root.spatial,
        super::types::WrittenSpatialFilter::Outside(ks) if ks.len() == 2
    ));
    assert_eq!(c1.first.root.edges[0].axis, PatternAxis::Prev);
    assert_eq!(c1.first.root.edges[0].target.class, ElementClass::Line);
    let c1_in = parser
        .parse(r#"match l: line inside("table") { next n: line }; emit l;"#.into())
        .expect("c1 line inside + next");
    assert!(matches!(
        &c1_in.first.root.spatial,
        super::types::WrittenSpatialFilter::Inside(ks) if ks.len() == 1
    ));
    // C2, C3, C4, C5
    let wave_c = parser
        .parse(
            r#"
            import const PAIRS from "pkg/tuples";
            const TRIPLES = [("a", "b", "c")];
            match e: elem { has a: attr }
            where (lower(e.static_name), a.static_name) in @PAIRS
              and (e.text, a.text, "c") not in @TRIPLES
              and len(leading_gap(a)) > 0
              and trailing_gap(e) starts_with "\n"
              and distinct_matches(a.string_decoded, "\\S+") < count_matches(a.string_decoded, "\\S+")
              and prior_count_in_file((e.start, a.static_name)) = 0
              and count_in_file((e.start, a.static_name)) > 0
              and ancestor_count(e, "list", "table") >= 1
              and child_count(e, "attr") > 0;
            emit e;
            "#
            .into(),
        )
        .expect("wave c combined");
    assert_eq!(wave_c.consts.len(), 2);
    assert_eq!(wave_c.first.conditions.len(), 9);
    // C4 post-capture condition routing (both `t.capture =` and `t.text capture =`)
    for cap_q in [
        r#"match t: token word where t.capture = "(best(?: practices?)?)" and t.text excludes "practices"; emit t;"#,
        r#"match t: token word where t.text capture = "(best(?: practices?)?)" and t.text excludes "practices"; emit t;"#,
    ] {
        let parsed = parser.parse(cap_q.into()).expect("post-capture filter");
        assert_eq!(parsed.first.root.properties.len(), 1);
        assert_eq!(parsed.first.conditions.len(), 1);
    }
    // Invalid tuple consts: arity 1 and mismatched row arity
    for bad in [
        r#"const BAD1 = [("only_one")]; match x: a; emit x;"#,
        r#"const BAD2 = [("a", "b"), ("x", "y", "z")]; match x: a; emit x;"#,
    ] {
        let err = parser.parse(bad.into()).expect_err(bad);
        assert!(matches!(err, PatternError::Rule(_)), "{bad}");
    }
}
