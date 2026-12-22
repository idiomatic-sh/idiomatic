//! Structural admission is closed over both provider vocabularies.
use super::interface::PatternPlanServicePort;
use super::types::{CaptureMode, Navigation, PatternFault, Seal};
use crate::cases;
use instrumentation::Off;
use ryo_relations::description::types::{FieldWord, KindWord};
use ryo_ryoql::pattern::types::PatternLibrary;

#[test]
fn expression_keys_only_compare_for_compatibility_with_other_keys() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = vec![KindWord::from("root".to_owned())];
    let lower = |predicate: &str| {
        let text =
            format!("match x: root {{has y: root}} where x.expression_key {predicate}; emit x;");
        planner.lower(text.as_str().into(), &vocabulary, 1_usize.into())
    };
    for valid in ["= y.expression_key", "!= y.expression_key"] {
        let _plan = lower(valid).expect("compatible domains");
    }
    for invalid in [
        r#"= "abc""#,
        "!= y.text",
        "< y.expression_key",
        ">= y.expression_key",
    ] {
        assert!(
            matches!(lower(invalid), Err(PatternFault::Element)),
            "{invalid}"
        );
    }
}

#[test]
fn ancestor_rejects_sibling_descendant_searches_after_expansion() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = vec![KindWord::from("node".to_owned())];
    let single = r#"pattern scope = "node" { contains "node" }; match x: "node" { ancestor @scope }; emit x;"#;
    let _plan = planner
        .lower(single.into(), &vocabulary, 1_usize.into())
        .expect("one descendant search is valid");
    let query = r#"pattern scope = "node" { contains "node" }; match x: "node" { ancestor @scope { contains "node" } }; emit x;"#;
    assert!(matches!(
        planner.lower(query.into(), &vocabulary, 1_usize.into()),
        Err(PatternFault::Element)
    ));
}

#[test]
fn resolves_fields_and_binds_scoped_counts() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    check(&planner);
}
fn check(planner: &impl PatternPlanServicePort) {
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["root", "list", "item", "plus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "items", "member"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let lower = |source| planner.lower(source, &vocabulary, 3_usize.into());
    let plan = lower("match x: root { items: list { count(member: item) > 7 } }; emit x;".into())
        .expect("bound plan");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    let edge = &plan.first.root.edges[0];
    assert_eq!(edge.navigation, Navigation::Field(1_u16.into()));
    assert_eq!(edge.target.edges[0].seal, Seal::MoreThan(7_usize.into()));
    assert!(matches!(
        lower("match x: root { bogus: item }; emit x;".into()),
        Err(PatternFault::Field(_))
    ));
    assert!(matches!(
        lower("match x: root; emit x suppress unknown(test);".into()),
        Err(PatternFault::Suppression(_))
    ));
    for bad in [
        "match x: absent; emit x;",
        "match x: root; emit y;",
        "pattern loop = @loop; match x: @loop; emit x;",
        "match x: token root; emit x;",
        "match x: root {not exists has y: item}; emit y;",
    ] {
        assert!(
            matches!(
                lower(bad.into()),
                Err(PatternFault::Kind(_)
                    | PatternFault::Definition(_)
                    | PatternFault::Binding(_)
                    | PatternFault::Element)
            ),
            "{bad}"
        );
    }
}

#[test]
fn regex_requires_a_lexical_binding_after_reference_expansion() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["fn", "ident", "plus", "minus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "op"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let lower = |source| planner.lower(source, &vocabulary, 1_usize.into());
    for source in [
        r#"match n: fn where n.matches = "foo"; emit n;"#,
        r#"match n: fn where n.capture = "(foo)"; emit n;"#,
        r#"pattern f = fn; match n: @f where n.excludes = "foo"; emit n;"#,
        r#"match n: fn where n.decoration_arguments matches "foo"; emit n;"#,
        "match n: fn { op: token plus } where n.op = minus; emit n;",
        r#"match n: fn where n.text matches "foo"; emit n;"#,
        r#"match n: fn { op: token plus } where n.text excludes "foo"; emit n;"#,
        r#"match n: fn where n.pattern_status matches "foo"; emit n;"#,
        r#"match n: fn where n.pattern_class matches "foo"; emit n;"#,
        "match n: fn where n.file matches 1; emit n;",
        "match n: fn where n.pattern_flags excludes 1; emit n;",
        "match n: fn where n.pattern_character matches 1; emit n;",
    ] {
        assert!(
            matches!(lower(source.into()), Err(PatternFault::Element)),
            "{source}"
        );
    }
    for source in [
        r#"match n: fn where n.text = "foo"; emit n;"#,
        r#"match n: token ident where n.capture = "(foo)"; emit n;"#,
        r#"match n: fn where n.string_decoded matches "foo"; emit n;"#,
        r#"match n: fn where n.file matches "^src/"; emit n;"#,
        r#"match n: fn where n.pattern_flags excludes "i"; emit n;"#,
        r#"match n: fn where n.pattern_character matches "[a-z]"; emit n;"#,
    ] {
        let _plan = lower(source.into()).expect("allowed text predicate");
    }
}

#[test]
fn specializes_an_imported_operator_after_refinement() {
    let mut library = PatternLibrary::default();
    let previous = library.0.insert(
        "arithmetic".to_owned().into(),
        "pattern sum = fn { op: token plus | minus };"
            .to_owned()
            .into(),
    );
    assert!(previous.is_none());
    let planner = crate::cases_test::graph::patterns_with_library(Off, Off, library);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["fn", "ident", "plus", "minus"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    vocabulary.fields = ["", "op"]
        .map(|word| FieldWord::from(word.to_owned()))
        .to_vec();
    let plan = planner
        .lower(
            "import pattern sum from arithmetic; match n: @sum where n.op = plus; emit n;".into(),
            &vocabulary,
            1_usize.into(),
        )
        .expect("refine");
    assert_eq!(plan.first.root.edges.len(), 0);
    assert_eq!(
        plan.first.root.tests,
        [super::types::StructuralTest::Tag(vec![2_u16.into()])]
    );
}

#[test]
fn path_predicates_require_declared_node_kinds() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["root", "child", "leaf"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    let lower = |query: &str| {
        let source = format!("match x: root where x.flow_path = {query}; emit x;");
        planner.lower(source.as_str().into(), &vocabulary, 2_usize.into())
    };
    for invalid in [
        r#"missing(root["["]/child)"#,
        r#"before(child,root/child,"[")"#,
    ] {
        assert!(matches!(lower(invalid), Err(PatternFault::Element)));
    }
    for query in [
        "missing(root/unknown)",
        "present(unknown/child)",
        "before(root|unknown,root/child)",
        "before(child,root/unknown)",
        "before(child,unknown/root)",
    ] {
        assert!(
            matches!(lower(query), Err(PatternFault::Kind(_))),
            "{query}"
        );
    }
    assert!(matches!(
        lower("repeated(root/leaf)"),
        Err(PatternFault::Element)
    ));
    assert_eq!(
        lower("missing(root/child)")
            .expect("declared chain")
            .first
            .conditions
            .len(),
        1
    );
    assert!(matches!(
        lower(r#""missing root/child""#),
        Err(PatternFault::Syntax(_))
    ));
}

#[test]
fn ancestor_products_are_checked_after_substitution() {
    let planner = crate::cases_test::graph::patterns(Off, Off);
    let mut vocabulary = cases::sample_kinds().0.remove(0);
    vocabulary.kinds = ["root", "item"]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec();
    for query in [
        "pattern indirect = root { contains item, contains item }; match n: item { ancestor @indirect }; emit n;",
        "pattern indirect = root { contains item }; match n: item { ancestor @indirect { contains item } }; emit n;",
    ] {
        assert!(matches!(
            planner.lower(query.into(), &vocabulary, 2_usize.into()),
            Err(PatternFault::Element)
        ));
    }
}
