//! Contract tests for `PatternLowerServicePort`.

use super::factory;
use super::interface::PatternLowerServicePort;
use super::types::{ConditionEnv, RuleDefs, ScalarDomain};
use crate::pattern_plan::concepts::pattern_lowerer::factory as lowerer_factory;
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::{PatternLibrary, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Shared contract checker verifying all six `PatternLowerServicePort` operations.
fn check(svc: impl PatternLowerServicePort) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let capabilities = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let rule = parser
        .parse("match x: root where x.source = abc; emit x;".into())
        .expect("parse rule");
    let plan = svc
        .lower_rule(&rule, &vocabulary, Count(1), capabilities)
        .expect("lower_rule");
    assert_eq!(svc.explain_plan(&plan).clauses, Count(1));

    let defs = RuleDefs {
        patterns: &rule.patterns,
        steps: &rule.steps,
        consts: &rule.consts,
    };
    let bound = svc
        .bind_clause_set(
            defs,
            &rule.first,
            &[],
            &vocabulary,
            Count(1),
            MultiValuedFields::EMPTY,
        )
        .expect("bind_clause_set");
    assert_eq!(bound.0.len(), 1);
    assert_eq!(
        svc.check_descendant_scans(
            &bound.0[0].matcher.root,
            &vocabulary,
            MultiValuedFields::EMPTY,
        ),
        Ok(())
    );

    let mut names = vec![WordText::from("x")];
    let aliases = BTreeMap::new();
    let mut env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: &[],
        vocabulary: &vocabulary,
        node_count: Count(1),
    };
    let slot = svc
        .resolve_slot(&WordText::from("x"), &mut env)
        .expect("resolve_slot");
    assert_eq!(slot, Count(0));
    let scalar = svc
        .lower_extract_scalar(&WrittenValue::Bytes(WordText::from("abc")), &mut env)
        .expect("lower_extract_scalar");
    assert_eq!(scalar.domain, ScalarDomain::Text);
}

#[test]
fn delegates_all_six_pattern_lower_operations() {
    check(factory::new(lowerer_factory::new(Off), Off));
}
