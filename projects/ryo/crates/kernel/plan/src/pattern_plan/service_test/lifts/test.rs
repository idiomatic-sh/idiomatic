//! Lifts (`const`, disjunctive patterns, `contains_self`, multi-branch `step`, inline regex) and Wave C tests.

use super::super as parent;
use crate::pattern_plan::interface::PatternPlanServicePort as _;
use crate::pattern_plan::types::{
    EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchProperty, Navigation, PatternFault,
    WrapperField,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, SyntaxProperty,
};
use ryo_ryoql::pattern::types::PatternLibrary;

#[test]
fn lowers_const_aliases_disjunctive_patterns_and_contains_self() -> Result<(), PatternFault> {
    let mut library = PatternLibrary::empty();
    assert!(
        library
            .0
            .insert(
                "pkg/shared".to_owned().into(),
                r#"const IMMUTABLE = ["int", "str"];"#.to_owned().into(),
            )
            .is_none()
    );
    let planner = parent::patterns_with_library(Off, Off, library);
    let mut vocabulary = parent::sample_vocab();
    vocabulary.roots = vec![KindWord::from("program".to_owned())];
    vocabulary.kinds = ["program", "func", "block", "return", "call", "scope", "tok"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "body", "arg", "callee"]
        .map(|name| FieldWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fixed = ["+", "|"]
        .map(|word| FixedName::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| {
        planner.lower_with_capabilities(
            query.into(),
            &vocabulary,
            6_usize.into(),
            parent::sample_caps(),
        )
    };

    // Lift 1: local + imported `const` aliases resolve into ByteSet / OpSpelling / SourceOneOf.
    let const_plan = lower(
        r#"
        const OPS = ["+"];
        import const IMMUTABLE from "pkg/shared";
        match c: call { arg: a: block where a.text in @IMMUTABLE } where c.op in @OPS and c.qualified_name not in @IMMUTABLE and c.file glob @IMMUTABLE;
        emit c;
        "#,
    )?;
    assert_eq!(const_plan.first.conditions.len(), 2);
    assert!(matches!(
        lower("match c: call where c.qualified_name in @MISSING; emit c;"),
        Err(PatternFault::Definition(_))
    ));
    assert!(matches!(
        lower(r#"const DUP = ["a"]; pattern DUP = call; match c: call; emit c;"#),
        Err(PatternFault::Duplicate(_))
    ));

    // Lift 2: disjunctive pattern bodies and inline `{ ... } | { ... }` with capture, regex, and Cartesian rails.
    let disj = lower(
        "pattern sink = call { arg: x: block } | func { body: x: block }; match @sink; emit x;",
    )?;
    assert_eq!(disj.alternatives.len(), 1);
    let inline_alt = lower("match c: call { arg: x: block } | { callee: x: block }; emit x;")?;
    assert_eq!(inline_alt.alternatives.len(), 1);
    let demorgan = lower(
        "pattern sink = call { arg: block } | return; match f: func { not exists body: @sink }; emit f;",
    )?;
    assert_eq!(demorgan.alternatives.len(), 0);
    assert_eq!(demorgan.first.root.edges.len(), 2);
    for (bad, expect_element) in [
        (
            "pattern bad = call { arg: x: block } | func { body: block }; match @bad; emit x;",
            false,
        ),
        (
            r#"pattern mixed = token tok | call; match x: @mixed where x.text matches "a"; emit x;"#,
            true,
        ),
        (
            "pattern scan = func { body: block } | func { contains call }; match x: call { ancestor program { has @scan } }; emit x;",
            true,
        ),
        (
            "match x: return { ancestor program { body: contains_self return } }; emit x;",
            true,
        ),
        (
            "match f: func { first body: contains_self return }; emit f;",
            true,
        ),
    ] {
        let fault = lower(bad).expect_err(bad);
        assert_eq!(
            matches!(fault, PatternFault::Element),
            expect_element,
            "{bad}: {fault:?}"
        );
    }

    // Lift 3: `contains_self` (field-rooted + standalone + De Morgan).
    let field_self =
        lower("match f: func { body: contains_self outside(scope) r: return }; emit r;")?;
    assert_eq!(field_self.alternatives.len(), 1);
    assert!(
        !field_self.alternatives[0].root.edges[0]
            .target
            .kinds
            .contains(&5_u16.into())
    );
    let absent_self =
        lower("match f: func { not exists body: contains_self outside(scope) return }; emit f;")?;
    assert_eq!(absent_self.alternatives.len(), 0);
    assert_eq!(absent_self.first.root.edges.len(), 2);
    let standalone = lower(
        "match e: block | return { contains_self r: return } where e.start = r.start; emit r;",
    )?;
    assert_eq!(standalone.alternatives.len(), 1);
    Ok(())
}

#[test]
fn lowers_multi_branch_steps_and_inline_not_exists_regex() -> Result<(), PatternFault> {
    let planner = parent::patterns(Off, Off);
    let mut vocabulary = parent::sample_vocab();
    vocabulary.kinds = [
        "decl",
        "pointer-type",
        "generic-type",
        "binary-expr",
        "prop",
        "tok",
    ]
    .map(|name| KindWord::from(name.to_owned()))
    .to_vec();
    vocabulary.fields = ["", "type", "left"]
        .map(|name| FieldWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fixed = ["|"].map(|word| FixedName::from(word.to_owned())).to_vec();
    let lower = |query: &str| {
        planner.lower_with_capabilities(
            query.into(),
            &vocabulary,
            5_usize.into(),
            parent::sample_caps(),
        )
    };

    // Lift 4: single named step preserves `EdgePath::Through`; multi/unfielded/predicated lowers to `ThroughAny`.
    let single = lower(
        r#"step g = "generic-type".type; match d: decl { type: through(g)* p: prop }; emit p;"#,
    )?;
    assert!(matches!(
        single.first.root.edges[0].through,
        EdgePath::Through(_)
    ));
    let multi = lower(
        r#"
        const UNION_OPS = ["|"];
        step peel = "pointer-type"._ | "generic-type".type | b: "binary-expr".left where b.op in @UNION_OPS;
        match d: decl { type: through(peel)* p: prop };
        emit p;
        "#,
    )?;
    assert!(matches!(
        &multi.first.root.edges[0].through,
        EdgePath::ThroughAny(branches)
            if branches.len() == 3 && branches[0].field == WrapperField::Any && branches[2].tests.len() == 1
    ));
    assert!(matches!(
        lower("step bad = tok._; match d: decl { type: through(bad)* p: prop }; emit p;"),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(
            r#"step bad = w: "binary-expr".left where w.text matches "x"; match d: decl { type: through(bad)* p: prop }; emit p;"#
        ),
        Err(PatternFault::Element)
    ));

    // Lift 5: inline `matches`/`excludes` inside `not exists` on bounded facts and tokens, rejecting Node text / closed enums.
    let inline_re = lower(
        r#"
        match d: decl {
            not exists has p: prop where p.static_name matches "^4[0-9]{2}$" and p.static_name excludes "^49",
            not exists has t: token tok where t.text matches "^_"
        };
        emit d;
        "#,
    )?;
    assert_eq!(inline_re.first.root.edges[0].target.tests.len(), 2);
    assert_eq!(inline_re.first.root.edges[1].target.tests.len(), 1);
    assert_eq!(usize::from(planner.explain(&inline_re).regex_predicates), 3);
    assert!(matches!(
        lower(r#"match d: decl { not exists has p: prop where p.text matches "^4" }; emit d;"#),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower(
            r#"match d: decl { not exists has p: prop where p.pattern_status matches "ok" }; emit d;"#
        ),
        Err(PatternFault::Element)
    ));
    Ok(())
}

fn wave_c_vocab() -> KindVocabulary {
    let mut vocabulary = parent::sample_vocab();
    vocabulary.kinds = ["code-block", "table", "elem", "attr", "word"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary
}

#[test]
fn wave_c_line_spatial_and_prev_next_contracts() -> Result<(), PatternFault> {
    let planner = parent::patterns(Off, Off);
    let vocabulary = wave_c_vocab();
    let lower = |query: &str| {
        planner.lower_with_capabilities(
            query.into(),
            &vocabulary,
            4_usize.into(),
            parent::sample_caps(),
        )
    };

    let line_out = lower(
        r#"match l: line outside("code-block") { prev p: line where p.text = "" } where l.text matches " +$"; emit l;"#,
    )?;
    assert!(matches!(
        &line_out.first.root.line_spatial,
        LineSpatialFilter::Outside(kinds) if kinds.len() == 1
    ));
    assert_eq!(line_out.first.root.edges[0].navigation, Navigation::Prev);
    assert_eq!(
        line_out.first.root.edges[0].target.element,
        MatchElement::Line
    );
    let line_in = lower(r#"match l: line inside("table") { next n: line }; emit l;"#)?;
    assert!(matches!(
        &line_in.first.root.line_spatial,
        LineSpatialFilter::Inside(kinds) if kinds.len() == 1
    ));
    assert!(matches!(
        lower(r#"match l: line outside("missing"); emit l;"#),
        Err(PatternFault::Kind(_))
    ));
    for bad in [
        r#"match e: elem outside("table"); emit e;"#,
        "match l: line { has x: elem }; emit l;",
        "match l: line { prev x: elem }; emit l;",
        "match e: elem { prev l: line }; emit e;",
    ] {
        assert!(matches!(lower(bad), Err(PatternFault::Element)), "{bad}");
    }
    Ok(())
}

#[test]
fn wave_c_tuples_gaps_distinct_and_depth_metrics() -> Result<(), PatternFault> {
    let planner = parent::patterns(Off, Off);
    let vocabulary = wave_c_vocab();
    let lower = |query: &str| {
        planner.lower_with_capabilities(
            query.into(),
            &vocabulary,
            4_usize.into(),
            parent::sample_caps(),
        )
    };

    let plan = lower(
        r#"
        const PAIRS = [("img", "align"), ("td", "width")];
        const WORDS = ["a", "b"];
        match e: elem { has a: attr }
        where (lower(e.static_name), a.static_name) in @PAIRS
          and leading_gap(a) matches "\n"
          and len(trailing_gap(e)) >= 0
          and distinct_matches(a.string_decoded, "\\S+") < count_matches(a.string_decoded, "\\S+")
          and prior_count_in_file((e.start, a.static_name)) = 0
          and count_in_file((e.start, a.static_name)) >= 1
          and first_in_file((e.start, a.static_name)) = (e.start, a.static_name)
          and ancestor_count(e, "table", "code-block") = 0
          and child_count(e, "attr") > 0;
        emit e;
        "#,
    )?;
    assert_eq!(plan.first.conditions.len(), 9);
    for bad in [
        r#"const PAIRS = [("a", "b")]; match e: elem { has a: attr } where (e.text, a.text, "c") in @PAIRS; emit e;"#,
        r#"const WORDS = ["a", "b"]; match e: elem { has a: attr } where (e.text, a.text) in @WORDS; emit e;"#,
        r#"const PAIRS = [("a", "b")]; match e: elem where e.text in @PAIRS; emit e;"#,
        r#"const PAIRS = [("a", "b")]; match e: elem where (e.start, e.text) in @PAIRS; emit e;"#,
        r#"match e: elem where distinct_matches(e.text, "\\S+") > 0; emit e;"#,
        r#"match e: elem where child_count(e, "word") > 0; emit e;"#,
    ] {
        assert!(matches!(lower(bad), Err(PatternFault::Element)), "{bad}");
    }
    assert!(matches!(
        lower(r#"match e: elem where ancestor_count(e, "nope") > 0; emit e;"#),
        Err(PatternFault::Kind(_))
    ));
    assert!(matches!(
        lower(r#"match e: elem where child_count(e, "nope") > 0; emit e;"#),
        Err(PatternFault::Kind(_))
    ));
    Ok(())
}

#[test]
fn keyed_descendant_inference_covers_root_nested_absent_and_probe_isolation()
-> Result<(), PatternFault> {
    let planner = parent::patterns(Off, Off);
    let mut vocabulary = parent::sample_vocab();
    vocabulary.kinds = ["module", "import", "alias", "delete", "name", "box"]
        .map(|name| KindWord::from(name.to_owned()))
        .to_vec();
    vocabulary.fields = ["names", "targets", "body"]
        .map(|name| FieldWord::from(name.to_owned()))
        .to_vec();
    let lower = |query: &str| {
        planner.lower_with_capabilities(
            query.into(),
            &vocabulary,
            6_usize.into(),
            parent::sample_caps(),
        )
    };
    let static_prop = MatchProperty::Fact(SyntaxProperty::StaticName);
    let binding_prop = MatchProperty::Fact(SyntaxProperty::BindingId);

    let root_inline = lower(
        "match s: module {
            contains imp: import { names: a: alias },
            contains r: name { not exists parent delete } where r.static_name = a.static_name and r.start < a.start
        }; exclude a;",
    )?;
    assert!(matches!(
        root_inline.first.root.edges[1].key,
        EdgeKey::Equal { owner, property, .. } if owner == 0_usize.into() && property == static_prop
    ));

    let root_top = lower(
        "match s: module { contains a: alias, contains r: name } where r.static_name = a.static_name; emit r;",
    )?;
    assert_eq!(
        root_top.first.root.edges[1].key,
        EdgeKey::Equal {
            sibling: 0_usize.into(),
            owner: 1_usize.into(),
            property: static_prop,
        }
    );
    let first_top = lower(
        "match s: module { contains a: alias, first contains r: name } where r.static_name = a.static_name; emit r;",
    )?;
    assert_eq!(first_top.first.root.edges[1].key, EdgeKey::Unkeyed);

    let nested_inline = lower(
        "match s: module {
            contains imp: import { names: a: alias },
            contains d: delete { targets: dn: name where dn.static_name = a.static_name } where d.start > a.start
        }; exclude a;",
    )?;
    assert!(matches!(
        nested_inline.first.root.edges[1].key,
        EdgeKey::Equal { owner, property, .. } if owner == 0_usize.into() && property == static_prop
    ));
    assert_eq!(
        nested_inline.first.root.edges[1].target.edges[0]
            .target
            .tests
            .len(),
        0
    );

    let absent_and_probe = lower(
        "match s: module {
            body: a: alias,
            not exists contains r: name where r.binding_id = a.binding_id,
            exists contains b: box { contains n: name where n.static_name = a.static_name },
            exists body: b2: box { contains n2: name where n2.static_name = a.static_name }
        }; emit a;",
    )?;
    assert!(matches!(
        absent_and_probe.first.root.edges[1].key,
        EdgeKey::Equal { property, .. } if property == binding_prop
    ));
    assert!(matches!(
        absent_and_probe.first.root.edges[2].key,
        EdgeKey::Equal { property, .. } if property == static_prop
    ));
    assert!(matches!(
        absent_and_probe.first.root.edges[3].target.edges[0].key,
        EdgeKey::Equal { property, .. } if property == static_prop
    ));
    Ok(())
}
