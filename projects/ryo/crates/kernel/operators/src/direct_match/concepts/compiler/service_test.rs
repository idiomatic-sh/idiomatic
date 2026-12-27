//! Unit proofs for `CompilerService` lowering, pushdown, and static `EXPLAIN` profiling.

mod exec_parity;
mod trie_and_screening;

use super::factory;
use super::interface::CompilerServicePort;
use crate::direct_match::concepts::vm_ir::trie::{SplitKey, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{LiteralScreen, NonAsciiScreen, RegexScreen};
use instrumentation::Off;
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

const fn normalized_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

const fn verbatim_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn check(subject: &impl CompilerServicePort) -> Result<(), DirectCompileError> {
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(7)],
                tests: vec![StructuralTest::OpSpelling(vec![WordText::from(
                    "==".to_owned(),
                )])],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let program = subject.compile_with_capabilities(&[], normalized_caps(), &[plan])?;
    assert_eq!(program.profile.rules, Count(1));
    assert_eq!(program.profile.clauses, Count(1));
    assert_eq!(program.profile.pushed_fact_predicates, Count(1));
    assert_eq!(program.profile.unpushed_fact_predicates, Count(0));
    Ok(())
}

#[test]
fn compiler_pushes_single_slot_fact_and_populates_explain_profile() -> Result<(), DirectCompileError>
{
    let compiler = factory::new(Off);
    check(&compiler)
}

#[test]
fn compiler_rejects_cyclic_edge_key() {
    let compiler = factory::new(Off);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(1),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert_eq!(
        compiler
            .compile_with_capabilities(&[], normalized_caps(), &[plan])
            .err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
}

/// Builds a `member { key: k: ident }` plan discriminating on `k.text` or `k.static_name`.
fn member_key_plan(key_text: &str, by_static_name: bool, prefix_bare_edge: bool) -> MatchPlan {
    let mut edges = Vec::new();
    if prefix_bare_edge {
        edges.push(StructuralEdge {
            navigation: Navigation::Field(FieldCode(1)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        });
    }
    let test = if by_static_name {
        StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from(key_text.to_owned())),
        }
    } else {
        StructuralTest::Source(WordText::from(key_text.to_owned()))
    };
    edges.push(StructuralEdge {
        navigation: Navigation::Field(FieldCode(1)),
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![test],
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    });
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges,
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn nested_field_split_compiles_text_and_static_name_hash_splits_even_with_bare_sibling_edge()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let keys = ["enum", "description", "$ref", "font-family", "eval"];

    // 1. Child field `Text` split (including a preceding bare edge on the same field).
    let text_plans: Vec<MatchPlan> = keys
        .iter()
        .map(|key| member_key_plan(key, false, true))
        .collect();
    let text_prog = compiler.compile_with_capabilities(&[], normalized_caps(), &text_plans)?;
    assert!(
        text_prog
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == FieldCode(1))),
        "expected TrieNode::Field on field 1"
    );
    assert!(
        text_prog.body.trie_arena.iter().any(|node| matches!(
            node,
            TrieNode::Split {
                key: SplitKey::Text(_),
                ..
            }
        )),
        "expected nested SplitKey::Text inside TrieNode::Field"
    );

    // 2. Child field `StaticName` split (including a preceding bare edge on the same field).
    let name_plans: Vec<MatchPlan> = keys
        .iter()
        .map(|key| member_key_plan(key, true, true))
        .collect();
    let name_prog = compiler.compile_with_capabilities(&[], normalized_caps(), &name_plans)?;
    assert!(
        name_prog.body.trie_arena.iter().any(|node| matches!(
            node,
            TrieNode::Split {
                key: SplitKey::StaticName(_),
                ..
            }
        )),
        "expected nested SplitKey::StaticName inside TrieNode::Field"
    );
    Ok(())
}

/// Builds a single-node `StructuralMatch` helper for concise compiler unit tests.
fn node_shape(
    kind: u16,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(kind)],
        tests,
        edges,
        capture,
    }
}

/// Wraps a `StructuralMatch` and condition list into a single-clause `MatchPlan`.
fn single_clause_plan(root: StructuralMatch, conditions: Vec<MatchCondition>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            extent: MatchExtent::Single,
            conditions,
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// Builds a direct structural edge helper.
fn direct_edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

#[test]
fn reset_to_root_unlocks_multi_step_parent_ascend_split() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let sec_parent = node_shape(
        1,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from("security".to_owned())),
        }],
        Vec::new(),
        CaptureMode::Local,
    );
    let arr_parent = node_shape(
        4,
        Vec::new(),
        vec![direct_edge(Navigation::Parent, Seal::Exists, sec_parent)],
        CaptureMode::Local,
    );
    let obj_parent = node_shape(
        3,
        Vec::new(),
        vec![direct_edge(Navigation::Parent, Seal::Exists, arr_parent)],
        CaptureMode::Local,
    );
    let key_child = node_shape(2, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let root = node_shape(
        1,
        Vec::new(),
        vec![
            direct_edge(Navigation::Field(FieldCode(1)), Seal::Exists, key_child),
            direct_edge(Navigation::Parent, Seal::Exists, obj_parent),
        ],
        CaptureMode::Project,
    );
    let prog = compiler.compile_with_capabilities(
        &[],
        normalized_caps(),
        &[single_clause_plan(root, Vec::new())],
    )?;
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::ResetToRoot { .. })),
        "expected ResetToRoot after Field split"
    );
    assert!(
        prog.body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Parent { steps: 3, .. })),
        "expected 3-step Parent ascent after ResetToRoot"
    );
    assert!(
        prog.body.trie_arena.iter().any(|node| matches!(
            node,
            TrieNode::Split {
                key: SplitKey::StaticName(_),
                ..
            }
        )),
        "expected StaticName split on 3-step Parent target"
    );
    Ok(())
}

#[test]
fn nested_string_decoded_and_negated_edge_screening() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let val_child = node_shape(2, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let eval_root = node_shape(
        1,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from("description".to_owned())),
        }],
        vec![direct_edge(
            Navigation::Field(FieldCode(2)),
            Seal::Exists,
            val_child,
        )],
        CaptureMode::Project,
    );
    let eval_plan = single_clause_plan(
        eval_root,
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StringDecoded)),
            comparison: Comparison::Matches,
            right: MatchValue::Bytes(WordText::from(r"eval\(".to_owned())),
        }],
    );
    let eval_prog = compiler.compile_with_capabilities(&[], normalized_caps(), &[eval_plan])?;
    assert!(
        !eval_prog.body.clauses[0].literal_groups.is_empty(),
        "nested StringDecoded regex with rare punctuation byte must be screened"
    );
    assert!(
        matches!(
            &eval_prog.body.literal_screen,
            LiteralScreen::Automaton { single_bytes, .. }
                if single_bytes.iter().any(|&(byte, _)| byte == b'(')
                    && single_bytes.iter().any(|&(byte, _)| byte == b'\\')
                    && single_bytes.iter().any(|&(byte, _)| byte == b'&')
        ),
        "StringDecoded screen must include rare byte plus \\\\ and & escape sentinels"
    );

    let forbidden = node_shape(
        2,
        vec![StructuralTest::Source(WordText::from(
            "forbidden".to_owned(),
        ))],
        Vec::new(),
        CaptureMode::Local,
    );
    let neg_root = node_shape(
        1,
        Vec::new(),
        vec![direct_edge(
            Navigation::Field(FieldCode(1)),
            Seal::Absent,
            forbidden,
        )],
        CaptureMode::Project,
    );
    let neg_prog = compiler.compile_with_capabilities(
        &[],
        normalized_caps(),
        &[single_clause_plan(neg_root, Vec::new())],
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
    let css_like_plans = vec![
        single_clause_plan(
            node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::StartsWith,
                right: MatchValue::Bytes(WordText::from("--".to_owned())),
            }],
        ),
        single_clause_plan(
            node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("(?i)^font-family$".to_owned())),
            }],
        ),
    ];

    let norm_prog = compiler.compile_with_capabilities(&[], normalized_caps(), &css_like_plans)?;
    assert_eq!(norm_prog.profile.pushed_fact_predicates, Count(2));
    assert_eq!(norm_prog.profile.unpushed_fact_predicates, Count(0));
    assert_eq!(norm_prog.body.clauses.len(), 2);
    assert!(norm_prog.body.clauses[0].literal_groups.is_empty());
    assert!(norm_prog.body.clauses[1].regex_ids.is_empty());

    let verb_caps = verbatim_caps();
    let verb_prog = compiler.compile_with_capabilities(&[], verb_caps, &css_like_plans)?;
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
fn single_kind_parent_probe_memoizes_and_retains_static_name_screen_in_unscreened_pack()
-> Result<(), DirectCompileError> {
    use crate::direct_match::concepts::vm_ir::ops::VmOp;
    use crate::direct_match::concepts::vm_ir::schema::EdgeId;

    let compiler = factory::new(Off);
    let sibling = node_shape(1, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let parent_with_child = node_shape(
        2,
        Vec::new(),
        vec![direct_edge(Navigation::Child, Seal::Exists, sibling)],
        CaptureMode::Local,
    );
    let screened_root = node_shape(
        1,
        Vec::new(),
        vec![direct_edge(
            Navigation::Parent,
            Seal::Exists,
            parent_with_child,
        )],
        CaptureMode::Project,
    );
    let screened_plan = single_clause_plan(
        screened_root,
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from("rare_sibling_key".to_owned())),
        }],
    );
    let unscreened_plan = single_clause_plan(
        node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        Vec::new(),
    );

    let verb_caps = verbatim_caps();
    let prog =
        compiler.compile_with_capabilities(&[], verb_caps, &[screened_plan, unscreened_plan])?;
    assert_eq!(prog.body.clauses.len(), 2);
    assert!(
        !prog.body.clauses[0].regex_ids.is_empty(),
        "parent-with-child StaticName screen must not be pruned by unscreened pack"
    );
    let has_memoized_parent = prog.body.clauses[0].vm.ops.iter().any(|op| {
        matches!(
            op,
            VmOp::ParentNodeMulti(data) if data.memo_id != EdgeId(0)
        )
    });
    assert!(
        has_memoized_parent,
        "single-kind row-independent parent probe with nested edges must emit memoized ParentNodeMulti"
    );
    Ok(())
}

#[test]
fn qualified_name_never_emits_raw_source_screens_under_verbatim_capability()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = verbatim_caps();

    let plans = vec![
        single_clause_plan(
            node_shape(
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
        single_clause_plan(
            node_shape(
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
        single_clause_plan(
            node_shape(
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
        single_clause_plan(
            node_shape(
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
    let eq_plan = single_clause_plan(
        node_shape(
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
    let in_plan = single_clause_plan(
        node_shape(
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
        let norm_prog = compiler.compile_with_capabilities(&[], normalized_caps(), &[plan])?;
        assert!(
            norm_prog.body.clauses[0].literal_groups.is_empty()
                && norm_prog.body.clauses[0].regex_ids.is_empty(),
            "Normalized provider must emit no raw-source screen for BindingTarget"
        );
    }

    // 2. Under `VerbatimOrBackslashEscaped`, BindingTarget MUST include both BACKSLASH and NON_ASCII_MARKER.
    for plan in [eq_plan, in_plan] {
        let verb_prog = compiler.compile_with_capabilities(&[], verbatim_caps(), &[plan])?;
        let groups = &verb_prog.body.clauses[0].literal_groups;
        assert_eq!(groups.len(), 1, "expected one BindingTarget literal group");
        let LiteralScreen::Automaton {
            single_bytes,
            non_ascii,
            ..
        } = &verb_prog.body.literal_screen
        else {
            panic!("expected LiteralScreen::Automaton for BindingTarget");
        };
        let NonAsciiScreen::At(non_ascii_id) = *non_ascii else {
            panic!("BindingTarget screen must include NON_ASCII_MARKER for NFKC identifiers");
        };
        let bs_id = single_bytes
            .iter()
            .find_map(|&(byte, id)| (byte == b'\\').then_some(id))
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
fn r2_23_compiled_multi_needle_requires_teddy_and_fails_loudly_without_fallback() {
    use crate::direct_match::concepts::vm_ir::search::{
        CompiledAsciiCiMultiNeedle, CompiledMultiNeedle, MultiNeedleMatch, SearchBuildError,
    };

    // Valid 1-pattern and multi-pattern case-sensitive sets succeed with mandatory Teddy.
    let one = CompiledMultiNeedle::build_standard_case_sensitive(&[b"needle_one"])
        .expect("single pattern builds mandatory Teddy searcher");
    assert_eq!(
        one.find_first(b"prefix needle_one suffix"),
        MultiNeedleMatch::Found {
            pattern: 0,
            resume_at: 7,
        }
    );

    let multi = CompiledMultiNeedle::build_standard_case_sensitive(&[b"alpha_beta", b"beta_gamma"])
        .expect("multi-pattern chunk builds mandatory Teddy searcher");
    let hay = b"xx alpha_beta_gamma yy";
    let MultiNeedleMatch::Found { pattern, resume_at } = multi.find_first(hay) else {
        panic!("expected leftmost match");
    };
    assert_eq!((pattern, resume_at), (0, 3));
    assert_eq!(
        multi.pattern_matches(1, &hay[resume_at..]),
        ryo_language::Flag::Raised
    );

    // 10-pattern chunk builds 2-level 8-needle sub-chunk Teddies and finds patterns across sub-chunks.
    let ten_owned: Vec<String> = (0_usize..10_usize)
        .map(|idx| format!("needle_item_{idx:02}"))
        .collect();
    let ten_refs: Vec<&[u8]> = ten_owned.iter().map(String::as_bytes).collect();
    let ten = CompiledMultiNeedle::build_standard_case_sensitive(&ten_refs)
        .expect("10-pattern chunk builds 2-level Teddy searcher");
    assert_eq!(ten.sub_chunk_count(), 2);
    assert_eq!(
        ten.find_sub_first(1, b"zz needle_item_09 zz"),
        MultiNeedleMatch::Found {
            pattern: 9,
            resume_at: 3,
        }
    );

    // Invalid empty or >64 pattern sets fail loudly (zero fallback to automaton).
    assert_eq!(
        CompiledMultiNeedle::build_standard_case_sensitive(&[]).err(),
        Some(SearchBuildError::MultiNeedle)
    );
    let owned_65: Vec<String> = (0_usize..65_usize)
        .map(|idx| format!("pat_{idx:04}"))
        .collect();
    let refs_65: Vec<&[u8]> = owned_65.iter().map(String::as_bytes).collect();
    assert_eq!(
        CompiledMultiNeedle::build_standard_case_sensitive(&refs_65).err(),
        Some(SearchBuildError::MultiNeedle)
    );

    // ASCII case-insensitive matcher is its own concrete type with zero fallback enum.
    let ci = CompiledAsciiCiMultiNeedle::build(&[b"AbCdEf"]).expect("CI automaton builds");
    assert_eq!(ci.is_match(b"xx abcdef yy"), ryo_language::Flag::Raised);
}
