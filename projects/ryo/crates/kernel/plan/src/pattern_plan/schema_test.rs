//! Coordinates, text and expression keys have disjoint domains.
use super::interface::PatternPlanServicePort as _;
use super::schema::ScalarDomain;
use super::types::{
    CaptureMode, Comparison, MatchProperty, MatchValue, PatternFault, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxProperty,
    SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;

#[test]
fn disjoint_domains() {
    let classify = |property| ScalarDomain::from(&MatchValue::Read(0_usize.into(), property));
    assert_eq!(classify(MatchProperty::Start), ScalarDomain::Number);
    assert_eq!(classify(MatchProperty::Text), ScalarDomain::Text);
    assert_eq!(
        classify(MatchProperty::Fact(SyntaxProperty::ExpressionKey)),
        ScalarDomain::Expression
    );
}

#[test]
fn lowers_correlated_not_exists_joins_and_file_stream_or_groups() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("assign".to_owned()),
            KindWord::from("name".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![
            FieldWord::from("target".to_owned()),
            FieldWord::from("value".to_owned()),
            FieldWord::from("body".to_owned()),
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let planner = crate::factory::new(parser, Off);

    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };

    let plan = planner
        .lower_with_capabilities(
            "
            match a: assign {
                target: t: name,
                not exists value: contains r: name where r.static_name = t.static_name and r.start > a.start
            } where (first_in_file(t.static_name) = t.static_name or prev_in_file(lower(t.static_name)) = lower(t.static_name));
            emit a;
            "
            .into(),
            &vocabulary,
            3_usize.into(),
            caps,
        )
        .expect("correlated not exists + file stream or group");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(
        plan.first.root.edges[0].target.capture,
        CaptureMode::Operand(1_usize.into())
    );
    let join_tests = &plan.first.root.edges[1].target.edges[0].target.tests;
    assert_eq!(join_tests.len(), 2);
    assert!(matches!(
        &join_tests[0],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            comparison: Comparison::Equal,
        } if other_slot.0 == 1
    ));
    assert!(matches!(
        &join_tests[1],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Greater,
        } if other_slot.0 == 0
    ));
    assert_eq!(plan.first.or_groups.len(), 1);

    // Reject forward reference to a sibling bound in a later edge.
    let later_sibling = planner.lower_with_capabilities(
        "
        match a: assign {
            not exists value: contains r: name where r.static_name = t.static_name,
            target: t: name
        };
        emit a;
        "
        .into(),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(matches!(later_sibling, Err(PatternFault::Binding(w)) if w.as_ref() == "t"));

    // Reject unbound capture inside correlated not exists.
    let unbound = planner.lower_with_capabilities(
        "
        match a: assign {
            not exists value: contains r: name where r.static_name = ghost.static_name
        };
        emit a;
        "
        .into(),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(matches!(unbound, Err(PatternFault::Binding(w)) if w.as_ref() == "ghost"));
}

#[test]
fn stage1_cartesian_guard_rejects_unkeyed_distinct_multi_valued_fields_and_accepts_singleton_or_keyed()
 {
    use ryo_relations::description::types::FieldCode;
    use ryo_relations::description::types::{
        MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
        SyntaxPropertyMask,
    };

    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("dict".to_owned()),
            KindWord::from("binary".to_owned()),
            KindWord::from("name".to_owned()),
        ],
        fields: vec![
            FieldWord::from("lhs".to_owned()),    // FieldCode(0) -> singleton
            FieldWord::from("rhs".to_owned()),    // FieldCode(1) -> singleton
            FieldWord::from("keys".to_owned()),   // FieldCode(2) -> multi-valued
            FieldWord::from("values".to_owned()), // FieldCode(3) -> multi-valued
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY
            .with(FieldCode::from(2_u16))
            .with(FieldCode::from(3_u16)),
    };
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let planner = crate::factory::new(parser, Off);

    // Positive 1: Two distinct singleton fields (`lhs` + `rhs`) are accepted.
    let singleton_ok = planner.lower_with_capabilities(
        "match b: binary { lhs: l: name, rhs: r: name } where l.text = r.text; emit b;".into(),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(singleton_ok.is_ok(), "singleton lhs + rhs must be accepted");

    // Negative: Two distinct unkeyed multi-valued fields (`keys` x `values`) are rejected.
    let unkeyed_multi = planner.lower_with_capabilities(
        "match d: dict { keys: k: name, values: v: name } where k.start < v.start; emit d;".into(),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert_eq!(
        unkeyed_multi,
        Err(PatternFault::Element),
        "unkeyed distinct multi-valued fields (keys x values) must be rejected"
    );

    // Positive 2: Keyed distinct multi-valued fields (`keys` + `values` linked by equality) are accepted.
    let keyed_multi = planner.lower_with_capabilities(
        "match d: dict { keys: k: name, values: v: name } where k.static_name = v.static_name; emit d;".into(),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(
        keyed_multi.is_ok(),
        "keyed multi-valued fields (keys + values with static_name equality) must be accepted"
    );
}

#[test]
fn stage1_cartesian_guard_rejects_multi_valued_named_wrapper_fanout() {
    use ryo_relations::description::types::FieldCode;
    use ryo_relations::description::types::{
        MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
        SyntaxPropertyMask,
    };

    // R4-P0-04: Independent captured traversals through a named multi-valued wrapper field
    // (`list.elts` on `[1, 2, 3] + [4, 5, 6]`) must be rejected by the logical Stage-1 guard.
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("binary".to_owned()),
            KindWord::from("list".to_owned()),
            KindWord::from("group".to_owned()),
            KindWord::from("num".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),      // FieldCode(0) -> NO_FIELD
            FieldWord::from("lhs".to_owned()),   // FieldCode(1) -> singleton
            FieldWord::from("rhs".to_owned()),   // FieldCode(2) -> singleton
            FieldWord::from("elts".to_owned()),  // FieldCode(3) -> multi-valued wrapper field
            FieldWord::from("inner".to_owned()), // FieldCode(4) -> singleton wrapper field
        ],
        fixed: vec![FixedName::from("+".to_owned())],
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY.with(FieldCode::from(3_u16)),
    };
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let planner = crate::factory::new(parser, Off);

    // Positive: singleton wrapper `group.inner` on both sides is bounded (at most 1x1).
    let singleton_wrapper = planner.lower_with_capabilities(
        "step w = group.inner; match b: binary { lhs: through(w)* l: num, rhs: through(w)* r: num } where l.start < r.start; emit b;".into(),
        &vocabulary,
        4_usize.into(),
        caps,
    );
    assert_eq!(
        singleton_wrapper.err(),
        None,
        "singleton named wrapper group.inner must remain accepted"
    );

    // Negative: multi-valued named wrapper `list.elts` on both sides fans out to N x M.
    let multi_wrapper = planner.lower_with_capabilities(
        "step w = list.elts; match b: binary { lhs: through(w)* l: num, rhs: through(w)* r: num } where l.start < r.start; emit b;".into(),
        &vocabulary,
        4_usize.into(),
        caps,
    );
    assert_eq!(
        multi_wrapper,
        Err(PatternFault::Element),
        "independent captured traversals through multi-valued wrapper list.elts must be rejected"
    );

    // Negative: multi-valued named wrapper inside multi-branch `ThroughAny` (`group.inner | list.elts`) is also rejected.
    let multi_branch_wrapper = planner.lower_with_capabilities(
        "step w = group.inner | list.elts; match b: binary { lhs: through(w)* l: num, rhs: through(w)* r: num } where l.start < r.start; emit b;".into(),
        &vocabulary,
        4_usize.into(),
        caps,
    );
    assert_eq!(
        multi_branch_wrapper,
        Err(PatternFault::Element),
        "ThroughAny containing a multi-valued named wrapper list.elts must be rejected"
    );
}
