//! Unit proofs for `CompilerService` lowering, pushdown, and static cost profiling.

use super::factory;
use super::interface::CompilerServicePort;
use crate::direct_match::concepts::compiler_dag_ir::types::{FieldNodeMask, IrNodeIdx};
use crate::direct_match::concepts::compiler_screening::types::{BucketScope, NodeExtract};
use crate::direct_match::concepts::compiler_shape::types::ClauseU16;
use crate::direct_match::concepts::compiler_trie::constants::NO_FIELD_BIND;
use crate::direct_match::concepts::compiler_trie::schema::FieldBindNode;
use crate::direct_match::concepts::compiler_trie::types::{FieldBindIdx, TrailSlot, TrieArenaIdx};
use crate::direct_match::concepts::compiler_vm::schema::{LeafOverrideEntry, PreparedLeafPatch};
use crate::direct_match::concepts::evaluator::factory as eval_factory;
use crate::direct_match::concepts::flow_reachability::factory as flow_factory;
use crate::direct_match::concepts::program_ir::schema::DirectoryGate;
use crate::direct_match::concepts::screen_ir::schema::LiteralScreen;
use crate::direct_match::concepts::screener::factory as screener_factory;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::vm_ir::schema::{
    CLAUSE_FAST_GATE_EMPTY, ClauseId, CompiledNeedle, EdgeId, SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_search::schema::{
    BoundedRegexPattern, BoundedRegexPatterns, ByteNeedles, SearchBuildError, SingleNeedleBytes,
    UnboundedRegexPattern,
};
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, LeafOverride, MultiLeafData, SplitKey, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use instrumentation::Off;
use regex_syntax::ParserBuilder;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

mod capabilities;
mod exec_parity;
mod screen_equiv;
mod trie_and_screening;
mod verify;

const fn normalized_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

const fn verbatim_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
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
fn single_kind_parent_probe_memoizes_and_retains_static_name_screen_in_unscreened_pack()
-> Result<(), DirectCompileError> {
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
fn dag_routed_descendant_edge_retains_regex_screen_in_unscreened_pack()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let desc_target = node_shape(3, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let desc_root = node_shape(
        1,
        Vec::new(),
        vec![direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            desc_target,
        )],
        CaptureMode::Project,
    );
    let screened_desc_plan = single_clause_plan(
        desc_root,
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from("rare_descendant_key".to_owned())),
        }],
    );
    let unscreened_plan = single_clause_plan(
        node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        Vec::new(),
    );

    let prog = compiler.compile_with_capabilities(
        &[],
        verbatim_caps(),
        &[screened_desc_plan, unscreened_plan],
    )?;
    assert_eq!(prog.body.clauses.len(), 2);
    assert!(
        !prog.body.clauses[0].regex_ids.is_empty(),
        "DAG-routed clause with Descendant edge must retain its regex screen in an unscreened pack"
    );
    Ok(())
}

#[test]
fn r2_23_compiled_multi_needle_requires_teddy_and_refuses_without_fallback() {
    // Valid 1-pattern and multi-pattern case-sensitive sets succeed with mandatory Teddy.
    let one = super::service::build_multi_needle_for_test(ByteNeedles(&[b"needle_one"]))
        .expect("single pattern builds mandatory Teddy searcher");
    let found_one = one
        .teddy
        .find(b"prefix needle_one suffix")
        .expect("matches");
    assert_eq!((found_one.pattern().as_usize(), found_one.start()), (0, 7));

    let multi =
        super::service::build_multi_needle_for_test(ByteNeedles(&[b"alpha_beta", b"beta_gamma"]))
            .expect("multi-pattern chunk builds mandatory Teddy searcher");
    let hay = b"xx alpha_beta_gamma yy";
    let found_multi = multi.teddy.find(hay).expect("expected leftmost match");
    let (pattern, resume_at) = (found_multi.pattern().as_usize(), found_multi.start());
    assert_eq!((pattern, resume_at), (0, 3));
    assert!(multi.finders[1].0.find(&hay[resume_at..]).is_some());

    // 10-pattern chunk builds a single-level Teddy searcher and per-needle finders across all 10 patterns.
    let ten_owned: Vec<String> = (0_usize..10_usize)
        .map(|idx| format!("needle_item_{idx:02}"))
        .collect();
    let ten_refs: Vec<&[u8]> = ten_owned.iter().map(String::as_bytes).collect();
    let ten = super::service::build_multi_needle_for_test(ByteNeedles(&ten_refs))
        .expect("10-pattern chunk builds single-level Teddy searcher");
    assert_eq!(ten.finders.len(), 10);
    let found_ten = ten
        .teddy
        .find(b"zz needle_item_09 zz")
        .expect("teddy matches");
    assert_eq!((found_ten.pattern().as_usize(), found_ten.start()), (9, 3));
    assert!(ten.finders[9].0.find(b"zz needle_item_09 zz").is_some());

    // Invalid empty or >64 pattern sets fail loudly (zero fallback to automaton).
    assert_eq!(
        super::service::build_multi_needle_for_test(ByteNeedles(&[])).err(),
        Some(SearchBuildError::MultiNeedle)
    );
    let owned_65: Vec<String> = (0_usize..65_usize)
        .map(|idx| format!("pat_{idx:04}"))
        .collect();
    let refs_65: Vec<&[u8]> = owned_65.iter().map(String::as_bytes).collect();
    assert_eq!(
        super::service::build_multi_needle_for_test(ByteNeedles(&refs_65)).err(),
        Some(SearchBuildError::MultiNeedle)
    );

    // ASCII case-insensitive matcher and bounded regex builders live in compiler screening service.
    let ci = super::service::build_ascii_ci_multi_needle_for_test(ByteNeedles(&[b"AbCdEf"]))
        .expect("CI automaton builds");
    assert!(ci.0.is_match(b"xx abcdef yy"));

    let byte_re = super::service::build_byte_regex_for_test(UnboundedRegexPattern("^foo_[0-9]+$"))
        .expect("valid byte regex");
    assert!(byte_re.0.is_match(b"foo_42"));
    assert_eq!(
        super::service::build_byte_regex_for_test(UnboundedRegexPattern("[unclosed")).unwrap_err(),
        SearchBuildError::Regex
    );

    let bounded = super::service::build_bounded_byte_regex_for_test(BoundedRegexPattern {
        pattern: "abc",
        size_limit: 1024 * 1024,
    })
    .expect("valid bounded byte regex");
    assert!(bounded.0.is_match(b"xxabcyy"));
    assert_eq!(
        super::service::build_bounded_byte_regex_for_test(BoundedRegexPattern {
            pattern: "[bad",
            size_limit: 1024,
        })
        .unwrap_err(),
        SearchBuildError::Regex
    );

    let set = super::service::build_byte_regex_set_for_test(BoundedRegexPatterns {
        patterns: &["alpha", "beta"],
        size_limit: 1024 * 1024,
    })
    .expect("valid regex set");
    assert!(set.0.is_match(b"beta"));
    assert_eq!(
        super::service::build_byte_regex_set_for_test(BoundedRegexPatterns {
            patterns: &["("],
            size_limit: 1024,
        })
        .unwrap_err(),
        SearchBuildError::Regex
    );

    let finder = super::service::build_byte_finder_for_test(SingleNeedleBytes(b"needle"));
    assert!(finder.0.find(b"find needle here").is_some());
}

#[test]
fn r8_p0_5_leaf_patch_invariants_fail_closed_with_invalid_capture() {
    let make_single_leaf = |cid: u16| TrieNode::SingleLeaf {
        cid,
        word: 0,
        bit: 1,
        gate: CLAUSE_FAST_GATE_EMPTY,
    };

    // 1. Missing fast_gates entry fails closed for both Direct and Resume single leaves.
    let mut direct_missing = make_single_leaf(2);
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut direct_missing,
            &[CLAUSE_FAST_GATE_EMPTY],
            &[],
            PreparedLeafPatch::Single(LeafOverrideEntry {
                cid: ClauseU16(2),
                leaf_override: LeafOverride::Direct(0),
            }),
        ),
        Err(DirectCompileError::InvalidCapture)
    );
    let mut resume_missing = make_single_leaf(2);
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut resume_missing,
            &[CLAUSE_FAST_GATE_EMPTY],
            &[],
            PreparedLeafPatch::Single(LeafOverrideEntry {
                cid: ClauseU16(2),
                leaf_override: LeafOverride::Resume(0),
            }),
        ),
        Err(DirectCompileError::InvalidCapture)
    );

    // 2. Mismatched override clause ID vs destination SingleLeaf fails closed.
    let mut mismatched = make_single_leaf(0);
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut mismatched,
            &[CLAUSE_FAST_GATE_EMPTY, CLAUSE_FAST_GATE_EMPTY],
            &[],
            PreparedLeafPatch::Single(LeafOverrideEntry {
                cid: ClauseU16(1),
                leaf_override: LeafOverride::Direct(0),
            }),
        ),
        Err(DirectCompileError::InvalidCapture)
    );

    // 3. Missing/dangling binding record or unsatisfied stream_fields bit fails closed.
    let valid_bind = FieldBindNode {
        parent: NO_FIELD_BIND,
        field_node_idx: IrNodeIdx(1),
        trail_idx: TrailSlot(1),
        trie_node_idx: TrieArenaIdx(7),
    };
    assert_eq!(
        super::service::collect_leaf_stream_field_tries_for_test(
            &[valid_bind],
            FieldBindIdx(0),
            FieldNodeMask(1_u64 << 1),
        ),
        Ok(vec![TrieArenaIdx(7)])
    );
    assert_eq!(
        super::service::collect_leaf_stream_field_tries_for_test(
            &[valid_bind],
            FieldBindIdx(99),
            FieldNodeMask(1_u64 << 1),
        ),
        Err(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::collect_leaf_stream_field_tries_for_test(
            &[valid_bind],
            FieldBindIdx(0),
            FieldNodeMask((1_u64 << 1) | (1_u64 << 2)),
        ),
        Err(DirectCompileError::InvalidCapture)
    );
}

#[test]
fn r9_p1_7_compiled_needle_builds_via_search_build_and_boxes_finder() {
    let multi = super::service::build_compiled_needle_for_test(SingleNeedleBytes(b"abc"));
    assert!(matches!(multi, CompiledNeedle::Finder(_, _)));
    assert_eq!(multi.as_ref(), b"abc");
    assert!(matches!(
        super::service::build_compiled_needle_for_test(SingleNeedleBytes(b"x")),
        CompiledNeedle::Byte(b'x')
    ));
    assert!(matches!(
        super::service::build_compiled_needle_for_test(SingleNeedleBytes(b"")),
        CompiledNeedle::Empty
    ));
}

#[test]
fn r9_p0_4_multi_leaf_override_and_gate_invariants_fail_closed() -> Result<(), DirectCompileError> {
    let clauses = ClauseSet {
        word0: 0,
        mask0: 0b11_u64,
        extra: Box::new([]),
    };
    let make_multi = || {
        TrieNode::Leaf(MultiLeafData {
            clauses: clauses.clone(),
            overrides_start: 0,
            overrides_len: 0,
        })
    };
    let three_gates = [CLAUSE_FAST_GATE_EMPTY; 3];
    let ov = |cid: u16, leaf_override: LeafOverride| LeafOverrideEntry {
        cid: ClauseU16(cid),
        leaf_override,
    };
    let foreign = [ov(2, LeafOverride::Direct(0))];
    let valid = [ov(0, LeafOverride::Direct(0))];
    let dup = [
        ov(0, LeafOverride::Direct(0)),
        ov(0, LeafOverride::Resume(1)),
    ];
    let mut scratch = Vec::new();

    // 1. Multi-leaf {0, 1} given override for valid clause ID 2 fails closed in commit and patch.
    assert_eq!(
        super::service::commit_multi_leaf_overrides_for_test(
            &clauses,
            &three_gates,
            &foreign,
            &mut scratch,
        )
        .err(),
        Some(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut make_multi(),
            &three_gates,
            &foreign,
            PreparedLeafPatch::Multi { start: 0, len: 1 },
        ),
        Err(DirectCompileError::InvalidCapture)
    );

    // 2. Missing fast_gates entry, duplicate cid, and OOB override slice all fail closed.
    assert_eq!(
        super::service::commit_multi_leaf_overrides_for_test(
            &clauses,
            &[CLAUSE_FAST_GATE_EMPTY],
            &valid,
            &mut scratch,
        )
        .err(),
        Some(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut make_multi(),
            &[CLAUSE_FAST_GATE_EMPTY],
            &valid,
            PreparedLeafPatch::Multi { start: 0, len: 1 },
        ),
        Err(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::commit_multi_leaf_overrides_for_test(
            &clauses,
            &three_gates,
            &dup,
            &mut scratch,
        )
        .err(),
        Some(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::patch_trie_leaf_node_for_test(
            &mut make_multi(),
            &three_gates,
            &valid,
            PreparedLeafPatch::Multi { start: 0, len: 2 },
        ),
        Err(DirectCompileError::InvalidCapture)
    );

    // 3. Valid multi-leaf commit + patch succeeds.
    let patch = super::service::commit_multi_leaf_overrides_for_test(
        &clauses,
        &[CLAUSE_FAST_GATE_EMPTY; 2],
        &valid,
        &mut scratch,
    )?;
    let mut leaf_ok = make_multi();
    super::service::patch_trie_leaf_node_for_test(
        &mut leaf_ok,
        &[CLAUSE_FAST_GATE_EMPTY; 2],
        &scratch,
        patch,
    )?;
    assert!(matches!(
        leaf_ok,
        TrieNode::Leaf(MultiLeafData {
            overrides_start: 0,
            overrides_len: 1,
            ..
        })
    ));
    Ok(())
}

#[test]
fn r9_p0_4_fused_dispatch_refuses_missing_gate() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let plan = single_clause_plan(
        node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        Vec::new(),
    );
    let prog = compiler.compile_with_capabilities(&[], normalized_caps(), &[plan])?;
    assert_eq!(
        super::service::build_fused_bucket_for_test(
            &prog.body.clauses,
            &[],
            &[ClauseId(0)],
            BucketScope::KindIndexed,
        )
        .err(),
        Some(DirectCompileError::InvalidCapture)
    );
    assert_eq!(
        super::service::build_line_dispatch_for_test(&prog.body.clauses, &[], &[ClauseId(0)]).err(),
        Some(DirectCompileError::InvalidCapture)
    );
    Ok(())
}

#[test]
fn screened_emit_with_unscreened_exclude_preserves_stage0_skipping_and_dir_gate()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);

    // Emit arm screened by EndsWith("dataclass") + unscreened Exclude arm (no literals).
    let emit_clause = MatchClause {
        root: node_shape(
            1,
            vec![StructuralTest::EndsWith(WordText::from("dataclass"))],
            Vec::new(),
            CaptureMode::Project,
        ),
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let exclude_clause = MatchClause {
        root: node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        extent: MatchExtent::Exclude(Count(0)),
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let plan = MatchPlan {
        first: emit_clause,
        alternatives: vec![exclude_clause],
    };

    let prog = compiler.compile_with_capabilities(&[], verbatim_caps(), &[plan])?;
    assert_eq!(
        prog.body.base_admit.any_unscreened,
        Flag::Lowered,
        "unscreened exclude arm must not disable pack-level Stage-0 screening"
    );
    assert!(
        matches!(prog.body.literal_screen, LiteralScreen::Automaton { .. }),
        "emit literal screen must not be pruned by unscreened exclude arm"
    );

    let screener = screener_factory::new(eval_factory::new(flow_factory::new(Off), Off), Off);
    let mut scratch = screener.new_scratch();
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "src/plain.py".into(),
            SourceBytes(b"def hello():\n    return 42\n"),
        ),
        Flag::Lowered,
        "Stage-0 screener must skip non-matching files before parsing"
    );
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "src/model.py".into(),
            SourceBytes(b"@dataclass\nclass Point:\n    x: int\n"),
        ),
        Flag::Raised,
        "Stage-0 screener must admit files matching the emit literal"
    );

    // Emit arm with directory prefix guard + unguarded Exclude arm preserves DirectoryGate::Prefixes.
    let dir_emit = MatchClause {
        root: node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        extent: MatchExtent::Single,
        conditions: vec![MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::File),
            comparison: Comparison::Glob,
            right: MatchValue::Bytes(WordText::from("src/models/*.py")),
        }],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let dir_exclude = MatchClause {
        root: node_shape(1, Vec::new(), Vec::new(), CaptureMode::Project),
        extent: MatchExtent::Exclude(Count(0)),
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let dir_prog = compiler.compile_with_capabilities(
        &[],
        verbatim_caps(),
        &[MatchPlan {
            first: dir_emit,
            alternatives: vec![dir_exclude],
        }],
    )?;
    assert!(
        matches!(
            &dir_prog.body.directory_gate,
            DirectoryGate::Prefixes(prefixes) if prefixes.as_ref() == [Box::from("src/models/")]
        ),
        "unguarded exclude arm must not collapse DirectoryGate::Prefixes into AllDirectories"
    );
    Ok(())
}

#[test]
fn literal_extraction_reclaims_obsolete_cartesian_products_in_linear_memory() {
    let suffix_len = 4_096_usize;
    let expected_words = 512_usize;
    let expected_word_len = 9_usize + suffix_len;
    let expected_data_bytes = expected_words * expected_word_len;
    // Cap peak live + pooled buffer capacity well below quadratic ~4.3 GiB retention.
    let peak_cap_bytes = expected_data_bytes * 6_usize;

    for pattern in [
        format!("(?i){}{}", "[ab]".repeat(9), "a".repeat(suffix_len)),
        format!("(?i){}{}", "[ab]".repeat(9), "(a)".repeat(suffix_len)),
    ] {
        let hir = ParserBuilder::new()
            .utf8(false)
            .build()
            .parse(&pattern)
            .expect("valid test regex");
        let result = super::service::extract_required_literals_with_peak_for_test(&hir, Count(512));
        let NodeExtract::Exact(run) = result.extract else {
            panic!(
                "expected Exact word run for pattern of len {}",
                pattern.len()
            );
        };
        assert_eq!(run.words.ends.len(), expected_words);
        assert_eq!(run.words.data.0.len(), expected_data_bytes);
        assert!(
            result.peak_buf_bytes.0 <= peak_cap_bytes,
            "peak literal extraction buffer capacity {} exceeded linear bound {} (final output {})",
            result.peak_buf_bytes.0,
            peak_cap_bytes,
            expected_data_bytes
        );
    }
}

#[test]
fn literal_extraction_compacts_final_retained_buffer_after_discarded_alternation() {
    let pattern = format!("(?:{}{}(x)|.)foo(bar)", "[ab]".repeat(9), "a".repeat(4_096));
    let hir = ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(&pattern)
        .expect("valid test regex");
    let result = super::service::extract_required_literals_with_peak_for_test(&hir, Count(512));
    let (NodeExtract::Exact(run) | NodeExtract::Required(run)) = result.extract else {
        panic!("expected required literal run for pattern ending in foo(bar)");
    };
    assert_eq!(run.words.ends.len(), 1_usize);
    assert_eq!(run.words.data.0.as_slice(), b"foobar");
    assert!(
        run.words.data.0.capacity() <= 1_024_usize,
        "retained literal data capacity {} leaked discarded alternation scratch buffer",
        run.words.data.0.capacity()
    );
    assert!(
        run.words.ends.capacity() <= 64_usize,
        "retained literal ends capacity {} leaked discarded alternation scratch buffer",
        run.words.ends.capacity()
    );
}

#[test]
fn literal_extraction_bounds_peak_memory_across_64_nested_discarded_alternations() {
    let prefix = format!("(?:{}{}(x)|.)foo(bar)", "[ab]".repeat(9), "a".repeat(4_096));
    let mut pattern = String::with_capacity(prefix.len() * 64_usize + 131_usize);
    for _ in 0_usize..64_usize {
        pattern.push_str(&prefix);
        pattern.push('(');
    }
    pattern.push_str("end");
    for _ in 0_usize..64_usize {
        pattern.push(')');
    }
    let hir = ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(&pattern)
        .expect("valid 64-level nested test regex");
    let result = super::service::extract_required_literals_with_peak_for_test(&hir, Count(512));
    let peak_cap_bytes = 16_usize * 1024_usize * 1024_usize;
    assert!(
        result.peak_buf_bytes.0 <= peak_cap_bytes,
        "64 nested discarded alternations retained {} peak bytes across suspended frames (cap {})",
        result.peak_buf_bytes.0,
        peak_cap_bytes
    );
}

#[test]
fn literal_extraction_compacts_directly_adopted_and_best_runs_before_concat_suspension() {
    // Place the 32-word x 1029-byte product (~33 KiB > 4 KiB compaction threshold, <= 64 KiB pool cap)
    // on the RIGHT operand of a concatenation so `dead_parts` actually seeds an oversized buffer in `state.pool`.
    let pooled_alt = format!("(?:x({}{})(x)|.)", "[ab]".repeat(5), "x".repeat(1_024));
    let peak_cap_bytes = 512_usize * 1024_usize;
    for suffix in ["a", "a+"] {
        let prefix = format!("{pooled_alt}{suffix}");
        let mut pattern = String::with_capacity(prefix.len() * 64_usize + 131_usize);
        for _ in 0_usize..64_usize {
            pattern.push_str(&prefix);
            pattern.push('(');
        }
        pattern.push_str("end");
        for _ in 0_usize..64_usize {
            pattern.push(')');
        }
        let hir = ParserBuilder::new()
            .utf8(false)
            .build()
            .parse(&pattern)
            .expect("valid 64-level nested pooled-buffer test regex");
        let result = super::service::extract_required_literals_with_peak_for_test(&hir, Count(512));
        assert!(
            result.peak_buf_bytes.0 <= peak_cap_bytes,
            "64 nested `{suffix}` frames retained {} peak bytes from recycled pool buffer (cap {})",
            result.peak_buf_bytes.0,
            peak_cap_bytes
        );
    }
}
