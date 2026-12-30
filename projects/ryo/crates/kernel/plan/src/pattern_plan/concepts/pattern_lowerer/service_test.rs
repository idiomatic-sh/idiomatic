//! Contract and unit tests for `PatternLowererServicePort`.

use super::factory;
use super::interface::PatternLowererServicePort;
use crate::pattern_lower::types::{ConditionEnv, RuleDefs, ScalarDomain};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, MatchValue, PatternFault, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxProperty,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::{MatchRule, PatternLibrary, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

mod expansion;
mod inversion;

pub(super) fn default_caps(multi_valued_fields: MultiValuedFields) -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

fn parse_rule(source: &str) -> MatchRule {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    parser.parse(source.into()).expect("valid RyoQL rule")
}

fn check(lowerer: &impl PatternLowererServicePort) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from("root".to_owned())],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let rule = parse_rule("match x: root where x.source = abc; emit x;");
    let caps = default_caps(MultiValuedFields::EMPTY);
    let plan = lowerer
        .lower_rule(&rule, &vocabulary, 1_usize.into(), caps)
        .expect("lower rule");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert!(plan.alternatives.is_empty());

    let defs = RuleDefs {
        patterns: rule.patterns.as_slice(),
        steps: rule.steps.as_slice(),
        consts: rule.consts.as_slice(),
    };
    let bound = lowerer
        .bind_clause_set(
            defs,
            &rule.first,
            &[],
            &vocabulary,
            1_usize.into(),
            caps.multi_valued_fields,
        )
        .expect("bind clause set");
    assert_eq!(bound.0.len(), 1);
    lowerer
        .check_descendant_scans(
            &bound.0[0].matcher.root,
            &vocabulary,
            caps.multi_valued_fields,
        )
        .expect("check descendant scans");

    let mut names = vec![WordText::from("x")];
    let aliases = BTreeMap::new();
    let mut env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: &[],
        vocabulary: &vocabulary,
        node_count: 1_usize.into(),
    };
    let start_scalar = lowerer
        .lower_extract_scalar(
            &WrittenValue::Property(WordText::from("x"), WordText::from("start")),
            &mut env,
        )
        .expect("start scalar");
    assert_eq!(start_scalar.domain, ScalarDomain::Number);
    let text_scalar = lowerer
        .lower_extract_scalar(
            &WrittenValue::Property(WordText::from("x"), WordText::from("text")),
            &mut env,
        )
        .expect("text scalar");
    assert_eq!(text_scalar.domain, ScalarDomain::Text);
    let expr_scalar = lowerer
        .lower_extract_scalar(
            &WrittenValue::Property(WordText::from("x"), WordText::from("expression_key")),
            &mut env,
        )
        .expect("expression_key scalar");
    assert_eq!(expr_scalar.domain, ScalarDomain::Expression);
    assert_eq!(
        lowerer
            .resolve_slot(&WordText::from("x"), &mut env)
            .expect("resolve existing slot"),
        Count(0)
    );
    assert_eq!(
        lowerer
            .resolve_slot(&WordText::from("y"), &mut env)
            .expect("resolve new slot"),
        Count(1)
    );
}

#[test]
fn pattern_lowerer_contract_covers_all_methods_and_scalar_domains() {
    check(&factory::new(Off));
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
    let lowerer = factory::new(Off);
    let caps = default_caps(MultiValuedFields::EMPTY);

    let rule = parse_rule(
        "
        match a: assign {
            target: t: name,
            not exists value: contains r: name where r.static_name = t.static_name and r.start > a.start
        } where (first_in_file(t.static_name) = t.static_name or prev_in_file(lower(t.static_name)) = lower(t.static_name));
        emit a;
        ",
    );
    let plan = lowerer
        .lower_rule(&rule, &vocabulary, 3_usize.into(), caps)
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

    let later_sibling = lowerer.lower_rule(
        &parse_rule(
            "match a: assign { not exists value: contains r: name where r.static_name = t.static_name, target: t: name }; emit a;",
        ),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(matches!(later_sibling, Err(PatternFault::Binding(w)) if w.as_ref() == "t"));

    let unbound = lowerer.lower_rule(
        &parse_rule(
            "match a: assign { not exists value: contains r: name where r.static_name = ghost.static_name }; emit a;",
        ),
        &vocabulary,
        3_usize.into(),
        caps,
    );
    assert!(matches!(unbound, Err(PatternFault::Binding(w)) if w.as_ref() == "ghost"));
}

#[test]
fn stage1_cartesian_guard_rejects_unkeyed_multi_valued_fields_and_wrappers() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("dict".to_owned()),
            KindWord::from("binary".to_owned()),
            KindWord::from("list".to_owned()),
            KindWord::from("group".to_owned()),
            KindWord::from("name".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),
            FieldWord::from("lhs".to_owned()),
            FieldWord::from("rhs".to_owned()),
            FieldWord::from("keys".to_owned()),
            FieldWord::from("values".to_owned()),
            FieldWord::from("elts".to_owned()),
            FieldWord::from("inner".to_owned()),
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let caps = default_caps(
        MultiValuedFields::EMPTY
            | FieldCode::from(3_u16)
            | FieldCode::from(4_u16)
            | FieldCode::from(5_u16),
    );
    let lowerer = factory::new(Off);

    let singleton_ok = lowerer
        .lower_rule(
            &parse_rule(
                "match b: binary { lhs: l: name, rhs: r: name } where l.text = r.text; emit b;",
            ),
            &vocabulary,
            5_usize.into(),
            caps,
        )
        .expect("singleton lhs + rhs must be accepted");
    assert_eq!(singleton_ok.first.root.edges.len(), 2);

    assert_eq!(
        lowerer.lower_rule(
            &parse_rule(
                "match d: dict { keys: k: name, values: v: name } where k.start < v.start; emit d;"
            ),
            &vocabulary,
            5_usize.into(),
            caps,
        ),
        Err(PatternFault::Element)
    );

    let keyed_multi = lowerer
        .lower_rule(
            &parse_rule("match d: dict { keys: k: name, values: v: name } where k.static_name = v.static_name; emit d;"),
            &vocabulary,
            5_usize.into(),
            caps,
        )
        .expect("keyed multi-valued fields accepted");
    assert_eq!(keyed_multi.first.root.edges.len(), 2);

    let singleton_wrapper = lowerer
        .lower_rule(
            &parse_rule("step w = group.inner; match b: binary { lhs: through(w)* l: name, rhs: through(w)* r: name } where l.start < r.start; emit b;"),
            &vocabulary,
            5_usize.into(),
            caps,
        )
        .expect("singleton wrapper through(w)* must be accepted");
    assert_eq!(singleton_wrapper.first.root.edges.len(), 2);

    for bad_wrapper in [
        "step w = list.elts; match b: binary { lhs: through(w)* l: name, rhs: through(w)* r: name } where l.start < r.start; emit b;",
        "step w = group.inner | list.elts; match b: binary { lhs: through(w)* l: name, rhs: through(w)* r: name } where l.start < r.start; emit b;",
    ] {
        assert_eq!(
            lowerer.lower_rule(&parse_rule(bad_wrapper), &vocabulary, 5_usize.into(), caps),
            Err(PatternFault::Element),
            "{bad_wrapper}"
        );
    }
}

#[test]
fn depth_3000_nested_descendant_and_bounded_chains_lower_linearly() {
    const DEPTH: usize = 3_000;
    let mut src = String::with_capacity(DEPTH * 18 + 32);
    src.push_str("match r: block");
    for _ in 0..DEPTH {
        src.push_str(" { contains block");
    }
    for _ in 0..DEPTH {
        src.push_str(" }");
    }
    src.push_str("; emit r;");

    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("block".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("unused".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let lowerer = factory::new(Off);
    let plan = lowerer
        .lower_rule(
            &parse_rule(&src),
            &vocab,
            Count(8),
            default_caps(MultiValuedFields::EMPTY),
        )
        .expect("depth-3000 nested contains lowers iteratively");
    let mut depth = 0_usize;
    let mut cursor = &plan.first.root;
    while let Some(edge) = cursor.edges.first() {
        depth += 1;
        cursor = &edge.target;
    }
    assert_eq!(depth, DEPTH);
    assert_eq!(plan.first.root.edges[0].key, EdgeKey::Unkeyed);
    assert!(matches!(
        MatchValue::Read(Count(0), MatchProperty::Start),
        MatchValue::Read(..)
    ));
}
