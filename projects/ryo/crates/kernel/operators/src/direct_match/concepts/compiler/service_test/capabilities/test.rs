//! Capability-driven screening tests (`EscapeIntroducers`, `BindingTargetSource`, `RawNameNormalization`).

use super::super as parent;
use crate::direct_match::concepts::compiler::factory;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screen_ir::schema::{
    ByteProfilePredicate, LiteralLane, LiteralScreen, RegexScreen, ScreenId,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DagRequiredOp;
use instrumentation::Off;
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchPlan, MatchProperty,
    MatchValue, Navigation, Seal, StructuralEdge, StructuralFactValue, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingTargetSource, EscapeIntroducers, ProviderCapabilities,
};
use ryo_relations::table::types::Count;
use std::slice;

fn eval_decoded_plan() -> MatchPlan {
    let val_child = parent::node_shape(2, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let eval_root = parent::node_shape(
        1,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from("description".to_owned())),
        }],
        vec![parent::direct_edge(
            Navigation::Field(FieldCode(2)),
            Seal::Exists,
            val_child,
        )],
        CaptureMode::Project,
    );
    parent::single_clause_plan(
        eval_root,
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StringDecoded)),
            comparison: Comparison::Matches,
            right: MatchValue::Bytes(WordText::from(r"eval\(".to_owned())),
        }],
    )
}

#[test]
fn escape_introducers_derive_exact_string_decoded_sentinels() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let eval_plan = eval_decoded_plan();

    // 1. EscapeIntroducers::Backslash emits `\\` sentinel ONLY (NO `&` sentinel!).
    let eval_prog = compiler.compile_with_capabilities(
        &[],
        parent::normalized_caps(),
        slice::from_ref(&eval_plan),
    )?;
    assert!(
        !eval_prog.body.clauses[0].literal_groups.is_empty(),
        "nested StringDecoded regex with rare punctuation byte must be screened"
    );
    assert!(
        matches!(
            &eval_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, .. }
                if lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'(')))
                    && lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'&')))
        ),
        "EscapeIntroducers::Backslash must include `\\` sentinel and NOT `&`"
    );

    // 2. EscapeIntroducers::BackslashAndAmpersand emits BOTH `\\` and `&` sentinels.
    let entity_caps = ProviderCapabilities {
        escape_introducers: EscapeIntroducers::BackslashAndAmpersand,
        ..parent::normalized_caps()
    };
    let entity_prog =
        compiler.compile_with_capabilities(&[], entity_caps, slice::from_ref(&eval_plan))?;
    assert!(
        matches!(
            &entity_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, .. }
                if lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'(')))
                    && lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'&')))
        ),
        "EscapeIntroducers::BackslashAndAmpersand must include both `\\` and `&` sentinels"
    );

    // 3. EscapeIntroducers::None emits NO escape sentinels at all.
    let no_esc_caps = ProviderCapabilities {
        escape_introducers: EscapeIntroducers::None,
        ..parent::normalized_caps()
    };
    let no_esc_prog =
        compiler.compile_with_capabilities(&[], no_esc_caps, slice::from_ref(&eval_plan))?;
    assert!(
        matches!(
            &no_esc_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, .. }
                if lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'(')))
                    && !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'&')))
        ),
        "EscapeIntroducers::None must emit zero escape sentinels"
    );

    // 4. EscapeIntroducers::UnicodeEscapeOnly emits multi-byte `"eval("` + `"\\u"` (NOT bare `\\`).
    let unicode_caps = ProviderCapabilities {
        escape_introducers: EscapeIntroducers::UnicodeEscapeOnly,
        ..parent::normalized_caps()
    };
    let unicode_prog =
        compiler.compile_with_capabilities(&[], unicode_caps, slice::from_ref(&eval_plan))?;
    assert!(
        matches!(
            &unicode_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, chunks, .. }
                if !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && !chunks.is_empty()
        ),
        "EscapeIntroducers::UnicodeEscapeOnly must screen via multi-byte literal + `\\u`, not bare `\\`"
    );

    // 5. EscapeIntroducers::HexUnicodeOrLineJoin emits multi-byte literal + typed prefixes (NOT bare `\\`).
    let hex_caps = ProviderCapabilities {
        escape_introducers: EscapeIntroducers::HexUnicodeOrLineJoin,
        ..parent::normalized_caps()
    };
    let hex_prog = compiler.compile_with_capabilities(&[], hex_caps, &[eval_plan])?;
    assert!(
        matches!(
            &hex_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, chunks, .. }
                if !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && !chunks.is_empty()
        ),
        "EscapeIntroducers::HexUnicodeOrLineJoin must screen via multi-byte literal + typed prefixes, not bare `\\`"
    );
    Ok(())
}

#[test]
fn escape_introducers_doubled_quote_adds_backslash_and_guards_quotes()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let doubled_caps = ProviderCapabilities {
        escape_introducers: EscapeIntroducers::DoubledQuote,
        ..parent::normalized_caps()
    };

    // 1. Non-quote rare byte `(` emits `\\` sentinel ONLY (NO `&`).
    let paren_prog =
        compiler.compile_with_capabilities(&[], doubled_caps, &[eval_decoded_plan()])?;
    assert!(
        matches!(
            &paren_prog.body.literal_screen,
            LiteralScreen::Automaton { lanes, .. }
                if lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'(')))
                    && lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
                    && !lanes.contains(&LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'&')))
        ),
        "EscapeIntroducers::DoubledQuote must emit `\\` sentinel and NOT `&`"
    );

    // 2. Quote-only StringDecoded literals must NOT emit raw-byte quote screens under DoubledQuote.
    for literal in ["'", "\"", "foo'bar", "a\"b"] {
        let quote_plan = parent::single_clause_plan(
            parent::node_shape(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StringDecoded,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(literal.to_owned())),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        );
        let quote_prog = compiler.compile_with_capabilities(&[], doubled_caps, &[quote_plan])?;
        assert!(
            quote_prog.body.clauses[0].literal_groups.is_empty(),
            "DoubledQuote must suppress raw-byte quote screening for `{literal}`"
        );
    }

    // 3. Negated Seal::Absent edges must never emit literal screens.
    let forbidden = parent::node_shape(
        2,
        vec![StructuralTest::Source(WordText::from(
            "forbidden".to_owned(),
        ))],
        Vec::new(),
        CaptureMode::Local,
    );
    let neg_root = parent::node_shape(
        1,
        Vec::new(),
        vec![parent::direct_edge(
            Navigation::Field(FieldCode(1)),
            Seal::Absent,
            forbidden,
        )],
        CaptureMode::Project,
    );
    let neg_prog = compiler.compile_with_capabilities(
        &[],
        parent::normalized_caps(),
        &[parent::single_clause_plan(neg_root, Vec::new())],
    )?;
    assert!(
        neg_prog.body.clauses[0].literal_groups.is_empty(),
        "negated Seal::Absent edges must never emit literal screens"
    );
    Ok(())
}

#[test]
fn static_name_affix_and_ci_regex_pushdown_and_capability_screening()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let affix_plans = vec![
        parent::single_clause_plan(
            parent::node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::StartsWith,
                right: MatchValue::Bytes(WordText::from("--".to_owned())),
            }],
        ),
        parent::single_clause_plan(
            parent::node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("(?i)^font-family$".to_owned())),
            }],
        ),
    ];

    let norm_prog =
        compiler.compile_with_capabilities(&[], parent::normalized_caps(), &affix_plans)?;
    assert_eq!(norm_prog.profile.pushed_fact_predicates, Count(2));
    assert_eq!(norm_prog.profile.unpushed_fact_predicates, Count(0));
    assert_eq!(norm_prog.body.clauses.len(), 2);
    assert!(norm_prog.body.clauses[0].literal_groups.is_empty());
    assert!(norm_prog.body.clauses[1].regex_ids.is_empty());

    let verb_caps = parent::verbatim_caps();
    let verb_prog = compiler.compile_with_capabilities(&[], verb_caps, &affix_plans)?;
    assert_eq!(verb_prog.body.clauses.len(), 2);
    assert!(
        !verb_prog.body.clauses[0].literal_groups.is_empty(),
        "StartsWith(\"--\") on StaticName must screen under VerbatimOrBackslashEscaped"
    );
    assert!(
        matches!(verb_prog.body.regex_screen, RegexScreen::Patterns { .. }),
        "CI StaticName must screen via RegexScreen under VerbatimOrBackslashEscaped"
    );
    Ok(())
}

#[test]
fn qualified_name_never_emits_raw_source_screens_under_verbatim_capability()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = parent::verbatim_caps();

    let plans = vec![
        parent::single_clause_plan(
            parent::node_shape(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::QualifiedName,
                    comparison: Comparison::Matches,
                    value: StructuralFactValue::Bytes(WordText::from("builtins")),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ),
        parent::single_clause_plan(
            parent::node_shape(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::QualifiedName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("lib.default")),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ),
        parent::single_clause_plan(
            parent::node_shape(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::QualifiedName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("package.default")),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ),
        parent::single_clause_plan(
            parent::node_shape(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::QualifiedName,
                    comparison: Comparison::In,
                    value: StructuralFactValue::ByteSet(vec![
                        WordText::from("builtins.print"),
                        WordText::from("package.default"),
                    ]),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ),
    ];

    for plan in plans {
        let prog = compiler.compile_with_capabilities(&[], caps, &[plan])?;
        assert!(
            prog.body.clauses[0].literal_groups.is_empty()
                && prog.body.clauses[0].regex_ids.is_empty()
                && prog.body.clauses[0].root_needles.is_empty(),
            "synthesized QualifiedName must never emit raw-source screens or required needles"
        );
    }
    Ok(())
}

#[test]
fn binding_target_screens_include_non_ascii_and_backslash_and_respect_normalization()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let eq_plan = parent::single_clause_plan(
        parent::node_shape(
            1,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::BindingTarget,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("FooBar")),
            }],
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let in_plan = parent::single_clause_plan(
        parent::node_shape(
            1,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::BindingTarget,
                comparison: Comparison::In,
                value: StructuralFactValue::ByteSet(vec![
                    WordText::from("FooBar"),
                    WordText::from("BazQux"),
                ]),
            }],
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
    );

    // 1. Under `Normalized`, BindingTarget MUST NOT emit raw-source screens.
    for plan in [eq_plan.clone(), in_plan.clone()] {
        let norm_prog =
            compiler.compile_with_capabilities(&[], parent::normalized_caps(), &[plan])?;
        assert!(
            norm_prog.body.clauses[0].literal_groups.is_empty()
                && norm_prog.body.clauses[0].regex_ids.is_empty(),
            "Normalized provider must emit no raw-source screen for BindingTarget"
        );
    }

    // 2. Under `MayBeSynthetic`, BindingTarget MUST NOT emit raw-source screens even when VerbatimOrBackslashEscaped.
    let synthetic_caps = ProviderCapabilities {
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        ..parent::verbatim_caps()
    };
    for plan in [eq_plan.clone(), in_plan.clone()] {
        let syn_prog = compiler.compile_with_capabilities(&[], synthetic_caps, &[plan])?;
        assert!(
            syn_prog.body.clauses[0].literal_groups.is_empty()
                && syn_prog.body.clauses[0].regex_ids.is_empty(),
            "MayBeSynthetic BindingTargetSource must emit no raw-source screen for BindingTarget"
        );
    }

    // 3. Under `VerbatimOrBackslashEscaped` + `BindingTargetSource::Verbatim`, BindingTarget MUST include both BACKSLASH and NON_ASCII_MARKER.
    for plan in [eq_plan, in_plan] {
        let verb_prog =
            compiler.compile_with_capabilities(&[], parent::verbatim_caps(), &[plan])?;
        let groups = &verb_prog.body.clauses[0].literal_groups;
        assert_eq!(groups.len(), 1, "expected one BindingTarget literal group");
        let LiteralScreen::Automaton { lanes, .. } = &verb_prog.body.literal_screen else {
            panic!("expected LiteralScreen::Automaton for BindingTarget");
        };
        let non_ascii_id = lanes
            .iter()
            .position(|lane| *lane == LiteralLane::ByteProfile(ByteProfilePredicate::NonAscii))
            .map(ScreenId)
            .expect("BindingTarget screen must include NON_ASCII_MARKER for NFKC identifiers");
        let bs_id = lanes
            .iter()
            .position(|lane| *lane == LiteralLane::ByteProfile(ByteProfilePredicate::Byte(b'\\')))
            .map(ScreenId)
            .expect("BindingTarget screen must include BACKSLASH_BYTES");
        assert!(
            groups[0].contains(&non_ascii_id),
            "BindingTarget literal group must contain NON_ASCII_MARKER ScreenId"
        );
        assert!(
            groups[0].contains(&bs_id),
            "BindingTarget literal group must contain BACKSLASH_BYTES ScreenId"
        );
    }
    Ok(())
}

#[test]
fn scoped_ancestor_guards_hoist_and_deduplicate_across_rules() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let make_guard = |seal| StructuralEdge {
        navigation: Navigation::Ancestor,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target: parent::node_shape(
            1,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("openapi")),
            }],
            Vec::new(),
            CaptureMode::Local,
        ),
    };
    let plan_pos_a = parent::single_clause_plan(
        parent::node_shape(
            2,
            Vec::new(),
            vec![make_guard(Seal::Exists)],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let plan_pos_b = parent::single_clause_plan(
        parent::node_shape(
            3,
            Vec::new(),
            vec![make_guard(Seal::Exists)],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let plan_neg = parent::single_clause_plan(
        parent::node_shape(
            4,
            Vec::new(),
            vec![make_guard(Seal::Absent)],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let prog = compiler.compile_with_capabilities(
        &[],
        parent::normalized_caps(),
        &[plan_pos_a, plan_pos_b, plan_neg],
    )?;
    assert_eq!(
        prog.body.scoped_guards.len(),
        1,
        "identical closed ancestor guards across 3 rules must deduplicate to 1 shared guard"
    );
    assert_eq!(prog.body.clauses.len(), 3);
    assert_eq!(prog.body.clauses[0].scoped_guards.req, 1);
    assert_eq!(prog.body.clauses[1].scoped_guards.req, 1);
    assert_eq!(prog.body.clauses[2].scoped_guards.forbid, 1);
    assert_eq!(
        prog.body.scoped_guard_kind_masks.get(1).copied(),
        Some(1),
        "trigger kind 1 must have guard bit 0 set"
    );
    Ok(())
}

fn canonical_plan_for_dag_op(op: DagRequiredOp, kind: u16) -> MatchPlan {
    let local = |test| parent::node_shape(kind, vec![test], Vec::new(), CaptureMode::Project);
    let root = match op {
        DagRequiredOp::SingleTag => local(StructuralTest::Tag(vec![KindBits::from(99_u16)])),
        DagRequiredOp::ExactOp => local(StructuralTest::OpSpelling(vec![WordText::from("+")])),
        DagRequiredOp::ExactSource => {
            local(StructuralTest::SourceOneOf(vec![WordText::from("exact")]))
        }
        DagRequiredOp::NotInSource => {
            local(StructuralTest::ExcludeSourceOneOf(vec![WordText::from(
                "bad",
            )]))
        }
        DagRequiredOp::SourcePrefix => local(StructuralTest::StartsWith(WordText::from("pre_"))),
        DagRequiredOp::SourceExcludePrefix => {
            local(StructuralTest::NotStartsWith(WordText::from("skip_")))
        }
        DagRequiredOp::SingleSourceRegex => local(StructuralTest::EndsWith(WordText::from("_end"))),
        DagRequiredOp::DagFact => local(StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Matches,
            value: StructuralFactValue::Bytes(WordText::from("^[a-z][a-zA-Z0-9]*$")),
        }),
        DagRequiredOp::DirectField => parent::node_shape(
            kind,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Field(FieldCode(1)),
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: parent::node_shape(
                    kind + 100,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::Equal,
                        value: StructuralFactValue::Bytes(WordText::from("key")),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            }],
            CaptureMode::Project,
        ),
        DagRequiredOp::ClosedChildScan => parent::node_shape(
            kind,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Child,
                through: EdgePath::Direct,
                seal: Seal::Absent,
                key: EdgeKey::Unkeyed,
                target: parent::node_shape(
                    kind + 100,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::In,
                        value: StructuralFactValue::ByteSet(vec![
                            WordText::from("example"),
                            WordText::from("examples"),
                        ]),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            }],
            CaptureMode::Project,
        ),
    };
    parent::single_clause_plan(root, Vec::new())
}

#[test]
fn dag_contract_every_required_op_compiles_to_direct_leaf() -> Result<(), DirectCompileError> {
    let all_ops = [
        DagRequiredOp::SingleTag,
        DagRequiredOp::ExactOp,
        DagRequiredOp::ExactSource,
        DagRequiredOp::NotInSource,
        DagRequiredOp::SourcePrefix,
        DagRequiredOp::SourceExcludePrefix,
        DagRequiredOp::SingleSourceRegex,
        DagRequiredOp::DagFact,
        DagRequiredOp::DirectField,
        DagRequiredOp::ClosedChildScan,
    ];
    let mut plans = Vec::with_capacity(all_ops.len() + 2);
    for (idx, op) in all_ops.into_iter().enumerate() {
        let kind = u16::try_from(idx + 10).unwrap_or(10);
        plans.push(canonical_plan_for_dag_op(op, kind));
    }
    // Also cover positive ClosedChildScan (`no-$ref-siblings` shape) & negated FactRegex (`Excludes`).
    plans.push(parent::single_clause_plan(
        parent::node_shape(
            50,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Child,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: parent::node_shape(
                    51,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::Unequal,
                        value: StructuralFactValue::Bytes(WordText::from("$ref")),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            }],
            CaptureMode::Project,
        ),
        Vec::new(),
    ));
    plans.push(parent::single_clause_plan(
        parent::node_shape(
            52,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::QualifiedName,
                comparison: Comparison::Excludes,
                value: StructuralFactValue::Bytes(WordText::from("^x-")),
            }],
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
    ));

    let compiler = factory::new(Off);
    let prog = compiler.compile_with_capabilities(&[], parent::normalized_caps(), &plans)?;
    assert!(
        prog.profile.dag_coverage.unfused_dag_required.is_empty(),
        "every DagRequiredOp must fuse into DecisionDag with zero leaks, got: {:?}",
        prog.profile.dag_coverage.unfused_dag_required
    );
    assert_eq!(
        prog.profile.dag_coverage.direct_leaf_entries,
        Count(plans.len()),
        "all {} canonical DagRequiredOp plans must promote to DirectLeaf",
        plans.len()
    );
    assert_eq!(prog.profile.dag_coverage.matcher_leaf_entries, Count(0));
    Ok(())
}
