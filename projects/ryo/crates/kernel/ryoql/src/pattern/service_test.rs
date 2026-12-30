//! Structural grammar successes and refusals.
use super::interface::PatternServicePort;
use super::types::PatternLibrary;
use super::types::{
    ElementClass, NodeProperty, PatternAxis, PatternError, PatternHead, Quantifier,
    WrittenSuppression,
};
use crate::query_tokens;
use instrumentation::Off;
use std::thread::Builder as ThreadBuilder;

#[test]
fn retains_nested_scopes_and_policy_arguments() {
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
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
        PatternLibrary::empty(),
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
    let mut library = PatternLibrary::empty();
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
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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
    let mut library = PatternLibrary::empty();
    let _old = library.0.insert(
        "marks".to_owned().into(),
        r#"comments("(?P<same>mute)","(?P<name>.+)");"#.to_owned().into(),
    );
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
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
    let mut library = PatternLibrary::empty();
    assert!(
        library
            .0
            .insert(
                "pkg/frag".to_owned().into(),
                r#"const IMMUTABLE = ["int", "str", "float", "bool",];"#
                    .to_owned()
                    .into(),
            )
            .is_none()
    );
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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
        assert!(matches!(
            fault,
            PatternError::Rule(_) | PatternError::Module(..)
        ));
    }
}

#[test]
fn disjunctive_pattern_bodies_and_inline_edge_alternatives_parse() {
    let mut library = PatternLibrary::empty();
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
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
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
    let mut library = PatternLibrary::empty();
    assert!(
        library
            .0
            .insert(
                "peel".to_owned().into(),
                r#"step peel = "pointer-type"._ | "generic-type".type | w: "binary-expr".left where w.op = "|";"#.to_owned().into(),
            )
            .is_none()
    );
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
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
        .parse(
            "match o: obj { not exists has p: prop where p.static_name matches 400 }; emit o;"
                .into(),
        )
        .expect_err("numeric rhs for matches");
    assert!(matches!(bad, PatternError::Rule(_)));
}

#[test]
fn scalar_transforms_file_stream_calls_and_inline_joins_parse() {
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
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
    let mut library = PatternLibrary::empty();
    assert!(
        library
            .0
            .insert(
                "pkg/tuples".to_owned().into(),
                r#"const PAIRS = [("img", "align"), ("td", "width",)];"#
                    .to_owned()
                    .into(),
            )
            .is_none()
    );
    let parser = crate::factory::new(query_tokens::factory::new(Off), library, Off);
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

#[test]
fn params_extract_and_compare_clauses_parse_cleanly() {
    let parser = crate::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let source = r#"
        param min_len: number;
        param prefix: text;
        param allowed: list<text>;
        param limits: list<number>;
        const NAMES = $allowed;
        match fn_node: fn_def { name: nm: ident, body: bd: block }
        where nm.text starts_with $prefix
          and nm.text in $allowed
          and len(bd.text) >= $min_len;
        extract funcs (file = fn_node.file, name = nm.text, body = bd.text, loc = fn_node.span);
        compare left in funcs, right in funcs
        where left.body = right.body
          and left.file < right.file
          and (left.name starts_with $prefix or right.name ends_with "_v2")
          and not exists (excl in "pkg.ignored" where excl.name = left.name)
          and exists (meta in "pkg.meta" where meta."item-key" = left.name)
          and count(ref_row in "pkg.refs" distinct file where ref_row.target = left.name) > 1
          and cyclic("pkg.edges", "src-col", "dst-col", left.name, right.name);
        emit left.loc (other = right.file, label = concat(left.name, ":", capture(right.name, "^([a-z]+)")));
    "#;
    let program = parser.parse_program(source.into()).expect("parse program");
    assert_eq!(program.params.len(), 4, "four declared params");
    assert_eq!(
        program.params[0].param_type,
        super::types::ParamType::Number,
        "number param"
    );
    assert_eq!(
        program.params[1].param_type,
        super::types::ParamType::Text,
        "text param"
    );
    assert_eq!(
        program.params[2].param_type,
        super::types::ParamType::TextList,
        "list<text> param"
    );
    assert_eq!(
        program.params[3].param_type,
        super::types::ParamType::NumberList,
        "list<number> param"
    );
    assert_eq!(program.extract_clauses.len(), 1, "one extract clause");
    assert_eq!(
        program.extract_clauses[0].columns.len(),
        4,
        "four extracted columns"
    );
    assert_eq!(program.compare_clauses.len(), 1, "one compare clause");
    let cmp = &program.compare_clauses[0];
    assert_eq!(cmp.bindings.len(), 2, "two compare bindings");
    assert_eq!(cmp.emit_alias.as_ref(), "left", "emit alias");
    assert!(
        matches!(
            &cmp.emit_column,
            super::types::WrittenEmitColumn::Explicit(col) if col.as_ref() == "loc"
        ),
        "explicit emit column"
    );
    assert_eq!(cmp.emit_fields.len(), 2, "two structured emit fields");

    // Hosted-only compare query without any match clause parses cleanly, including negative numbers and number lists.
    let hosted = r#"
        compare row in "host.entries"
        where row."min-bound" >= -10
          and row.kind in [1, 2, 3]
          and lower(strip_prefix(strip_suffix(row.label, ".rs"), "src/")) != "";
        emit row;
    "#;
    let hosted_prog = parser.parse_program(hosted.into()).expect("hosted compare");
    assert!(hosted_prog.match_clauses.is_empty(), "no match clauses");
    assert!(hosted_prog.extract_clauses.is_empty(), "no extract clauses");
    assert_eq!(hosted_prog.compare_clauses.len(), 1, "one hosted compare");
    assert_eq!(
        hosted_prog.compare_clauses[0].emit_column,
        super::types::WrittenEmitColumn::Implicit,
        "implicit emit column"
    );

    // Invalid param / compare forms are rejected.
    for bad in [
        "param x: unknown; match n: root; emit n;",
        "param x: list<bool>; match n: root; emit n;",
        "compare a in rel; ",
        "compare a in rel where count(b in rel) = ; emit a;",
        "",
    ] {
        let err = parser.parse_program(bad.into()).expect_err(bad);
        assert!(matches!(err, PatternError::Rule(_)), "{bad}");
    }
}

#[test]
fn r3_13_depth_3000_pattern_parse_clone_drop_on_512kib_stack() {
    const DEPTH: usize = 3_000;
    let handle = ThreadBuilder::new()
        .name(String::from("r3-13-ryoql-512k"))
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut src = String::with_capacity(DEPTH * 16 + 32);
            src.push_str("match r: block");
            for _ in 0..DEPTH {
                src.push_str(" { contains block");
            }
            for _ in 0..DEPTH {
                src.push_str(" }");
            }
            src.push_str("; emit r;");

            let tokens = query_tokens::factory::new(Off);
            let parser = crate::factory::new(tokens, PatternLibrary::empty(), Off);
            let rule = parser
                .parse(src.as_str().into())
                .expect("depth-3000 pattern parses iteratively");
            let cloned = rule.first.root.clone();
            let mut depth = 0_usize;
            let mut cur = &cloned;
            while let Some(edge) = cur.edges.first() {
                depth += 1;
                cur = &edge.target;
            }
            assert_eq!(depth, DEPTH, "cloned pattern preserves exact nesting depth");
            drop(cloned);
            drop(rule);
        })
        .expect("spawn 512 KiB stack test thread");
    handle
        .join()
        .expect("depth-3000 parse -> clone -> drop must not overflow 512 KiB stack");
}
