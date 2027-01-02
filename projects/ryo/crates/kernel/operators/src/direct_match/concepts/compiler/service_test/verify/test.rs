//! Unit proofs for post-compile `verify_direct_program` and shared `PackIdAllocator` isolation.

use crate::direct_match::concepts::compiler::factory;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::compiler::service;
use crate::direct_match::concepts::program_ir::schema::{TokenRootPresence, TokenRootVm};
use crate::direct_match::concepts::vm_ir::schema::{
    CLAUSE_FAST_GATE_EMPTY, ClauseId, EdgeId, TrieId,
};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, DirectLeafData, LeafOverride, MultiLeafData, ResumeLeafData, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{DirectProgram, DirectProgramBody};
use instrumentation::Off;
use ryo_language::{Flag, GrammarClosure, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;
use std::sync::Arc;

const fn test_caps() -> ProviderCapabilities {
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

fn node_plan(kind: u16) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(kind)],
                tests: Vec::new(),
                edges: Vec::new(),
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

fn with_mutated_body(
    base: &DirectProgram,
    mutate: impl FnOnce(&mut DirectProgramBody),
) -> DirectProgram {
    let mut body = (*base.body).clone();
    mutate(&mut body);
    DirectProgram {
        body: Arc::new(body),
        profile: base.profile.clone(),
    }
}

#[test]
fn verify_direct_program_rejects_corrupted_gates_and_leaf_invariants()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let base = compiler.compile_with_capabilities(
        &[],
        test_caps(),
        &[node_plan(1), node_plan(1), node_plan(2)],
    )?;
    service::verify_direct_program_for_test(&base)?;

    // 1. Missing fast_gates slot.
    let missing_gate = with_mutated_body(&base, |body| {
        body.fast_gates = Box::from(&body.fast_gates[..1]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&missing_gate),
        Err(DirectCompileError::InvalidCapture)
    );

    // 2. OOB SingleLeaf cid and mismatched word/bit.
    let oob_single_leaf = with_mutated_body(&base, |body| {
        body.trie_arena = Box::new([TrieNode::SingleLeaf {
            cid: 99,
            word: 1,
            bit: 1_u64 << 35_u32,
            gate: CLAUSE_FAST_GATE_EMPTY,
        }]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_single_leaf),
        Err(DirectCompileError::InvalidCapture)
    );
    let bad_single_bit = with_mutated_body(&base, |body| {
        body.trie_arena = Box::new([TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 0b10,
            gate: CLAUSE_FAST_GATE_EMPTY,
        }]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&bad_single_bit),
        Err(DirectCompileError::InvalidCapture)
    );

    // 3. OOB DirectPlanId on DirectLeaf and OOB ResumeSpecId on ResumeLeaf.
    let oob_direct_plan = with_mutated_body(&base, |body| {
        body.trie_arena = Box::new([TrieNode::DirectLeaf(DirectLeafData {
            cid: 0,
            word: 0,
            bit: 1,
            gate: CLAUSE_FAST_GATE_EMPTY,
            plan_id: 77,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_direct_plan),
        Err(DirectCompileError::InvalidCapture)
    );
    let oob_resume_spec = with_mutated_body(&base, |body| {
        body.trie_arena = Box::new([TrieNode::ResumeLeaf(ResumeLeafData {
            cid: 0,
            word: 0,
            bit: 1,
            gate: CLAUSE_FAST_GATE_EMPTY,
            spec_id: 12,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_resume_spec),
        Err(DirectCompileError::InvalidCapture)
    );

    // 4. OOB kind_tries TrieId.
    let oob_kind_trie = with_mutated_body(&base, |body| {
        body.kind_tries = Box::new([TrieId(999)]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_kind_trie),
        Err(DirectCompileError::InvalidCapture)
    );
    Ok(())
}

#[test]
fn verify_direct_program_rejects_corrupted_multi_leaf_overrides_and_dispatch_tables()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let base = compiler.compile_with_capabilities(
        &[],
        test_caps(),
        &[node_plan(1), node_plan(1), node_plan(2)],
    )?;
    let set_0_1 = ClauseSet {
        word0: 0,
        mask0: 0b11,
        extra: Box::new([]),
    };

    // 1. OOB override slice range on MultiLeaf.
    let oob_override_range = with_mutated_body(&base, |body| {
        body.leaf_overrides = Box::new([(0, LeafOverride::Direct(u16::MAX))]);
        body.trie_arena = Box::new([TrieNode::Leaf(MultiLeafData {
            clauses: set_0_1.clone(),
            overrides_start: 0,
            overrides_len: 2,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_override_range),
        Err(DirectCompileError::InvalidCapture)
    );

    // 2. Stray override cid (valid clause 2, but not a member of ClauseSet {0, 1}).
    let stray_override = with_mutated_body(&base, |body| {
        body.leaf_overrides = Box::new([(2, LeafOverride::Direct(u16::MAX))]);
        body.trie_arena = Box::new([TrieNode::Leaf(MultiLeafData {
            clauses: set_0_1.clone(),
            overrides_start: 0,
            overrides_len: 1,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&stray_override),
        Err(DirectCompileError::InvalidCapture)
    );

    // 3. Duplicate / non-ascending override cids.
    let dup_override = with_mutated_body(&base, |body| {
        body.leaf_overrides = Box::new([
            (0, LeafOverride::Direct(u16::MAX)),
            (0, LeafOverride::Direct(u16::MAX)),
        ]);
        body.trie_arena = Box::new([TrieNode::Leaf(MultiLeafData {
            clauses: set_0_1.clone(),
            overrides_start: 0,
            overrides_len: 2,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&dup_override),
        Err(DirectCompileError::InvalidCapture)
    );

    // 4. OOB DirectPlanId inside MultiLeaf override.
    let oob_multi_plan = with_mutated_body(&base, |body| {
        body.leaf_overrides = Box::new([(0, LeafOverride::Direct(42))]);
        body.trie_arena = Box::new([TrieNode::Leaf(MultiLeafData {
            clauses: set_0_1.clone(),
            overrides_start: 0,
            overrides_len: 1,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_multi_plan),
        Err(DirectCompileError::InvalidCapture)
    );

    // 5. OOB ClauseSet bit inside MultiLeaf.
    let oob_clause_set = with_mutated_body(&base, |body| {
        body.leaf_overrides = Box::new([]);
        body.trie_arena = Box::new([TrieNode::Leaf(MultiLeafData {
            clauses: ClauseSet {
                word0: 0,
                mask0: 1_u64 << 10,
                extra: Box::new([]),
            },
            overrides_start: 0,
            overrides_len: 0,
        })]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_clause_set),
        Err(DirectCompileError::InvalidCapture)
    );

    // 6. OOB TokenRoot / FusedDispatch / LineDispatch cids and mismatched token-root domain.
    let oob_token_root = with_mutated_body(&base, |body| {
        body.token_root_clauses = Box::new([ClauseId(99)]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_token_root),
        Err(DirectCompileError::InvalidCapture)
    );
    let non_token_in_fused = with_mutated_body(&base, |body| {
        body.node_any_token_dispatch.kind_only = Box::new([ClauseId(0)]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&non_token_in_fused),
        Err(DirectCompileError::InvalidCapture)
    );
    let oob_line_dispatch = with_mutated_body(&base, |body| {
        body.line_dispatch.kind_only = Box::new([ClauseId(99)]);
    });
    assert_eq!(
        service::verify_direct_program_for_test(&oob_line_dispatch),
        Err(DirectCompileError::InvalidCapture)
    );
    Ok(())
}

fn collect_memo_edge_ids(ops: &[VmOp], out: &mut Vec<EdgeId>) {
    for op in ops {
        if let VmOp::ParentNodeMulti(data) | VmOp::AncestorNode(data) | VmOp::NearestNode(data) = op
        {
            if data.memo_id != EdgeId(0) {
                out.push(data.memo_id);
            }
        } else if let VmOp::DescendantAxis(data) = op {
            if data.edge_id != EdgeId(0) {
                out.push(data.edge_id);
            }
        } else if let VmOp::SiblingAxis(data) = op
            && data.edge_id != EdgeId(0)
        {
            out.push(data.edge_id);
        }
    }
}

#[test]
fn shared_pack_id_allocator_yields_disjoint_edge_ids_across_main_and_token_vms()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    // Grammar marks kind 1 and 2 as AST nodes, leaving kind 10 as a lexical token kind so
    // `MatchElement::Element` over kinds [1, 10] compiles BOTH a main VM and a Dedicated token VM.
    let grammar = [
        GrammarClosure {
            root: 1,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 2,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ];
    let make_element_plan = |tag: &str| {
        let leaf_child = StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(1)],
            tests: vec![StructuralTest::Source(WordText::from(tag.to_owned()))],
            edges: Vec::new(),
            capture: CaptureMode::Local,
        };
        let parent_with_child = StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Child,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: leaf_child,
            }],
            capture: CaptureMode::Local,
        };
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Element,
                    kinds: vec![KindBits(1), KindBits(10)],
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: parent_with_child,
                    }],
                    capture: CaptureMode::Project,
                },
                extent: MatchExtent::Single,
                conditions: Vec::new(),
                or_groups: Vec::new(),
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        }
    };

    let prog = compiler.compile_with_capabilities(
        &grammar,
        test_caps(),
        &[make_element_plan("alpha"), make_element_plan("beta")],
    )?;
    assert_eq!(prog.profile.clauses, Count(2));
    service::verify_direct_program_for_test(&prog)?;

    let mut all_ids = Vec::new();
    let mut dedicated_count = 0_usize;
    for clause in &prog.body.clauses {
        collect_memo_edge_ids(&clause.vm.ops, &mut all_ids);
        if let TokenRootPresence::Token(meta) = &clause.token_root
            && let TokenRootVm::Dedicated(tok_vm) = &meta.vm
        {
            dedicated_count += 1;
            collect_memo_edge_ids(&tok_vm.ops, &mut all_ids);
        }
    }
    assert_eq!(dedicated_count, 2);
    assert!(
        all_ids.len() >= 4,
        "expected memoized edge IDs across both main and dedicated token VMs, got {all_ids:?}"
    );
    let unique: BTreeSet<u32> = all_ids.iter().map(|id| id.0).collect();
    assert_eq!(
        unique.len(),
        all_ids.len(),
        "edge IDs collided across main and dedicated token VMs: {all_ids:?}"
    );
    Ok(())
}

#[test]
fn token_root_owner_kinds_pruned_by_grammar_children_preserves_valid_leaves_and_open_world()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    // Kind 1: leaf owning only ident/name-token (12) — cannot own lpar (10) or rpar (11).
    // Kind 2: compound expression owning lpar (10), rpar (11), ident (12), and child kind 1.
    // Kind 3: undeclared open-world node (absent from grammar) — must remain permitted.
    let grammar = [
        GrammarClosure {
            root: 1,
            children: vec![12],
            descendants: vec![12],
        },
        GrammarClosure {
            root: 2,
            children: vec![1, 10, 11, 12],
            descendants: vec![1, 10, 11, 12],
        },
    ];
    let make_token_parent_plan = |tok_kind: u16, req_child: Option<u16>| {
        let mut parent_edges = Vec::new();
        if let Some(child_kind) = req_child {
            parent_edges.push(StructuralEdge {
                navigation: Navigation::Child,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Token,
                    kinds: vec![KindBits(child_kind)],
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Local,
                },
            });
        }
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Token,
                    kinds: vec![KindBits(tok_kind)],
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(1), KindBits(2), KindBits(3)],
                            tests: Vec::new(),
                            edges: parent_edges,
                            capture: CaptureMode::Local,
                        },
                    }],
                    capture: CaptureMode::Project,
                },
                extent: MatchExtent::Single,
                conditions: Vec::new(),
                or_groups: Vec::new(),
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        }
    };

    // Clause 0: lpar (10) with parent([1, 2, 3]) + child(rpar 11).
    // Clause 1: leaf-owned ident (12) with parent([1, 2, 3]) — leaf kind 1 CAN own 12.
    let prog = compiler.compile_with_capabilities(
        &grammar,
        test_caps(),
        &[
            make_token_parent_plan(10, Some(11)),
            make_token_parent_plan(12, None),
        ],
    )?;
    let TokenRootPresence::Token(lpar_meta) = &prog.body.clauses[0].token_root else {
        panic!("clause 0 must compile as token root");
    };
    assert_eq!(lpar_meta.has_owner_kinds, Flag::Raised);
    assert_eq!(
        lpar_meta.owner_kinds[KindBits(1)],
        Flag::Lowered,
        "leaf kind 1 cannot own lpar/rpar and must be pruned from owner_kinds"
    );
    assert_eq!(
        lpar_meta.owner_kinds[KindBits(2)],
        Flag::Raised,
        "compound kind 2 owns lpar/rpar and must remain in owner_kinds"
    );
    assert_eq!(
        lpar_meta.owner_kinds[KindBits(3)],
        Flag::Raised,
        "undeclared open-world kind 3 must remain permitted in owner_kinds"
    );

    let TokenRootPresence::Token(ident_meta) = &prog.body.clauses[1].token_root else {
        panic!("clause 1 must compile as token root");
    };
    assert_eq!(ident_meta.has_owner_kinds, Flag::Raised);
    assert_eq!(
        ident_meta.owner_kinds[KindBits(1)],
        Flag::Raised,
        "leaf kind 1 declares ident (12) as a direct child and must NOT be pruned"
    );
    Ok(())
}

#[test]
fn token_root_owner_kinds_pruning_preserves_open_world_kinds_above_max_kind()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let grammar = vec![
        GrammarClosure {
            root: 1,
            children: vec![12],
            descendants: vec![12],
        },
        GrammarClosure {
            root: 2,
            children: vec![1, 10, 11],
            descendants: vec![1, 10, 11, 12],
        },
    ];
    // Bare token root with `parent()` (no parent kind filter -> `has_owner_kinds == Flag::Lowered`).
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(10)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: Vec::new(),
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let prog = compiler.compile_with_capabilities(&grammar, test_caps(), &[plan])?;
    let TokenRootPresence::Token(meta) = &prog.body.clauses[0].token_root else {
        panic!("clause must compile as token root");
    };
    assert_eq!(meta.has_owner_kinds, Flag::Raised);
    assert_eq!(
        meta.owner_kinds[KindBits(1)],
        Flag::Lowered,
        "declared leaf kind 1 cannot own token 10"
    );
    assert_eq!(
        meta.owner_kinds[KindBits(2)],
        Flag::Raised,
        "declared compound kind 2 owns token 10"
    );
    for raw in [13_u16, 200_u16, 500_u16, 1023_u16] {
        assert_eq!(
            meta.owner_kinds[KindBits(raw)],
            Flag::Raised,
            "undeclared open-world kind {raw} above max_kind must stay raised after pruning"
        );
    }
    Ok(())
}
