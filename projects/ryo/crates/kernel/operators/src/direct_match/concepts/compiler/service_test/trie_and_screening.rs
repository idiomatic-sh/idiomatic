//! Contract tests for `TrieAscent` anti-`O(K^2)` structural bans and sound `StaticName`/ancestor screening.

use super::super::factory;
use super::super::interface::CompilerServicePort as _;
use crate::direct_match::concepts::vm_ir::trie::{SplitKey, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::RegexScreen;
use instrumentation::Off;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

fn node(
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

fn direct_edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

fn plan(root: StructuralMatch, conditions: Vec<MatchCondition>) -> MatchPlan {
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

fn verbatim_caps(multi_fields: &[FieldCode]) -> ProviderCapabilities {
    let mut mvf = MultiValuedFields::EMPTY;
    for &field in multi_fields {
        mvf = mvf.with(field);
    }
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: mvf,
    }
}

fn normalized_caps() -> ProviderCapabilities {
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

#[test]
fn parent_ascend_forbids_multi_valued_field_and_allows_single_valued_field()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let keys_field = FieldCode(1);
    let single_field = FieldCode(2);
    let caps = verbatim_caps(&[keys_field]);

    // 1. `match k2: tuple { parent dict { keys: k1: tuple } }` with `keys` multi-valued:
    // MUST NEVER build `TrieNode::Field { field: keys }` under `TrieNode::Parent` (and should not
    // waste a `TrieNode::Parent` hop when `keys` is the only edge on `dict`).
    let key_sibling = node(2, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let dict_only_multi = node(
        1,
        Vec::new(),
        vec![direct_edge(
            Navigation::Field(keys_field),
            Seal::Exists,
            key_sibling,
        )],
        CaptureMode::Local,
    );
    let root_only_multi = node(
        2,
        Vec::new(),
        vec![direct_edge(
            Navigation::Parent,
            Seal::Exists,
            dict_only_multi,
        )],
        CaptureMode::Project,
    );
    let prog_only_multi =
        compiler.compile_with_capabilities(&[], caps, &[plan(root_only_multi, Vec::new())])?;
    assert!(
        !prog_only_multi
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == keys_field)),
        "multi-valued field split under Parent ascent is O(K^2) and must never be built"
    );
    assert!(
        !prog_only_multi
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Parent { .. })),
        "multi-valued field alone must not count as a parent discriminator"
    );

    // 2. When `parent dict` has BOTH multi-valued `keys` and single-valued `single_field`,
    // `Parent` ascent builds `Field { field: single_field }` while NEVER building `Field { field: keys }`.
    let dict_mixed = node(
        1,
        Vec::new(),
        vec![
            direct_edge(
                Navigation::Field(keys_field),
                Seal::Exists,
                node(2, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1))),
            ),
            direct_edge(
                Navigation::Field(single_field),
                Seal::Exists,
                node(
                    3,
                    vec![StructuralTest::Source(WordText::from("target"))],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            ),
        ],
        CaptureMode::Local,
    );
    let root_mixed = node(
        2,
        Vec::new(),
        vec![direct_edge(Navigation::Parent, Seal::Exists, dict_mixed)],
        CaptureMode::Project,
    );
    let prog_mixed =
        compiler.compile_with_capabilities(&[], caps, &[plan(root_mixed, Vec::new())])?;
    assert!(
        prog_mixed
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Parent { .. })),
        "single-valued field on parent remains a valid O(1) parent discriminator"
    );
    assert!(
        prog_mixed
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == single_field)),
        "single-valued field split remains allowed under Parent ascent"
    );
    assert!(
        !prog_mixed
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Field { field, .. } if *field == keys_field)),
        "multi-valued field split must still be forbidden under Parent ascent"
    );
    Ok(())
}

#[test]
fn parent_ascend_forbids_child_kind_split() -> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = verbatim_caps(&[]);
    let child_plans: Vec<MatchPlan> = (3_u16..7_u16)
        .map(|child_kind| {
            let parent_shape = node(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("container")),
                }],
                vec![direct_edge(
                    Navigation::Child,
                    Seal::Exists,
                    node(child_kind, Vec::new(), Vec::new(), CaptureMode::Local),
                )],
                CaptureMode::Local,
            );
            plan(
                node(
                    2,
                    Vec::new(),
                    vec![direct_edge(Navigation::Parent, Seal::Exists, parent_shape)],
                    CaptureMode::Project,
                ),
                Vec::new(),
            )
        })
        .collect();
    let prog_child = compiler.compile_with_capabilities(&[], caps, &child_plans)?;
    assert!(
        prog_child
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Parent { .. })),
        "parent with StaticName still builds Parent ascent"
    );
    assert!(
        !prog_child
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::ChildKind { .. })),
        "ChildKind split under Parent ascent is O(K^2) and must never be built"
    );
    Ok(())
}

#[test]
fn positive_ancestor_edges_extract_static_and_qualified_name_screens()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = verbatim_caps(&[]);

    // 1. Positive `ancestor root_map { has oa where oa.static_name = "openapi" }`.
    let oa = node(3, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let root_map = node(
        2,
        Vec::new(),
        vec![direct_edge(Navigation::Child, Seal::Exists, oa)],
        CaptureMode::Local,
    );
    let anc_openapi = plan(
        node(
            1,
            Vec::new(),
            vec![direct_edge(Navigation::Ancestor, Seal::Exists, root_map)],
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from("openapi")),
        }],
    );
    let prog_verb =
        compiler.compile_with_capabilities(&[], caps, std::slice::from_ref(&anc_openapi))?;
    assert!(
        !prog_verb.body.clauses[0].regex_ids.is_empty(),
        "positive ancestor StaticName = \"openapi\" must be screened under VerbatimOrBackslashEscaped"
    );
    assert!(
        matches!(prog_verb.body.regex_screen, RegexScreen::Patterns { .. }),
        "expected RegexScreen::Patterns for \"openapi\""
    );
    let prog_norm = compiler.compile_with_capabilities(&[], normalized_caps(), &[anc_openapi])?;
    assert!(
        prog_norm.body.clauses[0].regex_ids.is_empty()
            && prog_norm.body.clauses[0].literal_groups.is_empty(),
        "Normalized StaticName provider must never emit raw-byte screens"
    );

    // 2. Positive `ancestor guard: if { test: tc where tc.qualified_name in [...] }`
    // must NOT emit unsound raw-source screens because QualifiedName can be synthesized.
    let tc = node(4, Vec::new(), Vec::new(), CaptureMode::Operand(Count(1)));
    let guard_if = node(
        2,
        Vec::new(),
        vec![direct_edge(
            Navigation::Field(FieldCode(1)),
            Seal::Exists,
            tc,
        )],
        CaptureMode::Local,
    );
    let anc_qual = plan(
        node(
            1,
            Vec::new(),
            vec![direct_edge(Navigation::Ancestor, Seal::Exists, guard_if)],
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::QualifiedName)),
            comparison: Comparison::In,
            right: MatchValue::ByteSet(vec![
                WordText::from("typing.TYPE_CHECKING"),
                WordText::from("typing_extensions.TYPE_CHECKING"),
            ]),
        }],
    );
    let prog_qual = compiler.compile_with_capabilities(&[], caps, &[anc_qual])?;
    assert!(
        prog_qual.body.clauses[0].literal_groups.is_empty()
            && prog_qual.body.clauses[0].regex_ids.is_empty(),
        "synthesized QualifiedName must never extract unsound file-level screens"
    );
    Ok(())
}

#[test]
fn positive_parent_nearest_ancestor_screen_and_negated_ancestor_does_not()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = verbatim_caps(&[]);

    for (nav, key) in [
        (Navigation::Parent, "properties"),
        (Navigation::Nearest, "$ref"),
        (Navigation::Ancestor, "TYPE_CHECKING"),
    ] {
        let edge_target = node(
            2,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from(key)),
            }],
            Vec::new(),
            CaptureMode::Local,
        );
        let clause_plan = plan(
            node(
                1,
                Vec::new(),
                vec![direct_edge(nav, Seal::Exists, edge_target)],
                CaptureMode::Project,
            ),
            Vec::new(),
        );
        let prog = compiler.compile_with_capabilities(&[], caps, &[clause_plan])?;
        assert!(
            !prog.body.clauses[0].regex_ids.is_empty()
                || !prog.body.clauses[0].literal_groups.is_empty(),
            "positive {nav:?} StaticName = {key:?} must be screened cleanly"
        );
    }

    let neg_anc = plan(
        node(
            1,
            Vec::new(),
            vec![direct_edge(
                Navigation::Ancestor,
                Seal::Absent,
                node(
                    2,
                    vec![
                        StructuralTest::Fact {
                            property: SyntaxProperty::StaticName,
                            comparison: Comparison::Equal,
                            value: StructuralFactValue::Bytes(WordText::from("openapi")),
                        },
                        StructuralTest::Source(WordText::from("openapi")),
                    ],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let prog_neg = compiler.compile_with_capabilities(&[], caps, &[neg_anc])?;
    assert!(
        prog_neg.body.clauses[0].literal_groups.is_empty()
            && prog_neg.body.clauses[0].regex_ids.is_empty(),
        "negated Seal::Absent ancestor edge must never emit file-level screens"
    );
    Ok(())
}

#[test]
fn static_name_non_verbatim_bytes_never_emit_unsound_screens_or_needles()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    let caps = verbatim_caps(&[]);

    // Exact/affix StaticName containing quotes, whitespace, newlines, or `.` without any safe
    // high-value segment MUST emit zero literal screens, zero regex screens, and zero root needles.
    let unsafe_exact = ["_'_", "foo bar", "foo\nbar", "foo.bar", "foo\"bar", "_ _"];
    for name in unsafe_exact {
        let clause_plan = plan(
            node(
                1,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(name)),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        );
        let prog = compiler.compile_with_capabilities(&[], caps, &[clause_plan])?;
        assert!(
            prog.body.clauses[0].literal_groups.is_empty()
                && prog.body.clauses[0].regex_ids.is_empty()
                && prog.body.clauses[0].root_needles.is_empty(),
            "unsafe StaticName {name:?} must not emit verbatim screen or root needle"
        );
    }

    for affix in ["_'_", "_ _", "_.", "-\n", "-\""] {
        let clause_plan = plan(
            node(1, Vec::new(), Vec::new(), CaptureMode::Project),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::StartsWith,
                right: MatchValue::Bytes(WordText::from(affix)),
            }],
        );
        let prog = compiler.compile_with_capabilities(&[], caps, &[clause_plan])?;
        assert!(
            prog.body.clauses[0].literal_groups.is_empty()
                && prog.body.clauses[0].regex_ids.is_empty()
                && prog.body.clauses[0].root_needles.is_empty(),
            "unsafe StaticName StartsWith({affix:?}) must not emit verbatim screen or root needle"
        );
    }

    // Dotted/spaced StaticName WITH a safe contiguous ASCII segment screens on that safe segment only.
    let dotted_safe = plan(
        node(
            1,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("foo.openapi")),
            }],
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let prog_dotted = compiler.compile_with_capabilities(&[], caps, &[dotted_safe])?;
    assert!(
        !prog_dotted.body.clauses[0].regex_ids.is_empty(),
        "\"foo.openapi\" should screen on safe segment \"openapi\""
    );
    if let RegexScreen::Patterns { ci_chunks, .. } = &prog_dotted.body.regex_screen {
        // Soundness check: the compiled CI automaton must match "foo . openapi" (spaced dot!)
        // because it screens for "openapi", NOT verbatim "foo.openapi".
        let matched = ci_chunks
            .iter()
            .any(|chunk| chunk.ac.is_match(b"[foo . openapi]") == Flag::Raised);
        assert!(
            matched,
            "dotted StaticName screen must match spaced TOML/Python spelling \"[foo . openapi]\""
        );
    } else {
        panic!("expected RegexScreen::Patterns for \"foo.openapi\"");
    }
    Ok(())
}

/// Multiple witnesses to a local existential must never multiply an outer capture.
#[test]
fn a_name_probe_below_a_captured_field_keeps_existential_cardinality()
-> Result<(), DirectCompileError> {
    let probe = FieldCode(1);
    let child = FieldCode(2);
    let witness = node(
        3,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::NotIn,
            value: StructuralFactValue::ByteSet(vec![WordText::from("skip")]),
        }],
        Vec::new(),
        CaptureMode::Local,
    );
    let captured = node(
        2,
        Vec::new(),
        vec![direct_edge(Navigation::Field(probe), Seal::Exists, witness)],
        CaptureMode::Operand(Count(1)),
    );
    let root = node(
        1,
        Vec::new(),
        vec![direct_edge(
            Navigation::Field(child),
            Seal::Exists,
            captured,
        )],
        CaptureMode::Project,
    );
    let mut rule = plan(root, Vec::new());
    rule.first.extent = MatchExtent::Span(Count(1));
    let program =
        factory::new(Off).compile_with_capabilities(&[], verbatim_caps(&[probe]), &[rule])?;
    assert!(!program.body.trie_arena.iter().any(|node|
        matches!(node, TrieNode::Field { field, stream_children: Flag::Raised, .. } if *field == probe)));
    Ok(())
}

/// A set of equivalent spellings must not multiply the suffix of a decision path.
#[test]
fn duplicate_heavy_name_domains_share_their_continuation() -> Result<(), DirectCompileError> {
    let mut words: Vec<_> = (0..63).map(|i| WordText::from(format!("k{i}"))).collect();
    words.push(WordText::from("k0"));
    let tests = [SyntaxProperty::StaticName, SyntaxProperty::QualifiedName].map(|property| {
        StructuralTest::Fact {
            property,
            comparison: Comparison::In,
            value: StructuralFactValue::ByteSet(words.clone()),
        }
    });
    let root = node(1, tests.into(), Vec::new(), CaptureMode::Project);
    let program = factory::new(Off).compile_with_capabilities(
        &[],
        normalized_caps(),
        &[plan(root, Vec::new())],
    )?;
    let size = program.body.trie_arena.len();
    assert!(
        (3..=6).contains(&size),
        "expected two splits and one shared leaf, got {size} nodes"
    );
    Ok(())
}

/// A multi-item property cannot be reduced to a scalar lookup by removing
/// duplicate entries from a domain above the planner's exact-split limit.
#[test]
fn repeated_large_binding_domains_keep_multi_item_evaluation() -> Result<(), DirectCompileError> {
    let rules = ["a", "b"].map(|word| {
        let test = StructuralTest::Fact {
            property: SyntaxProperty::BindingTarget,
            comparison: Comparison::In,
            value: StructuralFactValue::ByteSet(vec![WordText::from(word); 65]),
        };
        plan(
            node(1, vec![test], Vec::new(), CaptureMode::Project),
            Vec::new(),
        )
    });
    let program = factory::new(Off).compile_with_capabilities(&[], normalized_caps(), &rules)?;
    assert!(!program.body.trie_arena.iter().any(|op| {
        matches!(
            op,
            TrieNode::Split {
                key: SplitKey::BindingTarget(_),
                ..
            }
        )
    }));
    Ok(())
}
