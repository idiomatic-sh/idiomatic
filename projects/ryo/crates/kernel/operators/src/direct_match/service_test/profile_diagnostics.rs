//! Unit tests for static `ProgramProfile` shared-prefix and screen-ROI diagnostics.

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::schema::{FirstStepSignature, SharedPrefixGroup, TargetKindSummary};
use super::harness::{DirectTestError, QuietKit};
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

const fn verbatim_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn node_shape(
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds,
        tests,
        edges,
        capture,
    }
}

fn token_shape(
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Token,
        kinds,
        tests,
        edges: Vec::new(),
        capture,
    }
}

fn simple_plan(root: StructuralMatch) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

fn edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

fn build_shared_prefix_fixture_plans() -> Vec<MatchPlan> {
    let mut plans = Vec::new();
    // 4 clauses: kind 10 -> first step Field(1) Exists Node Single(20)
    for name in ["alpha_one", "beta_two", "gamma_three", "delta_four"] {
        plans.push(simple_plan(node_shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                node_shape(
                    vec![KindBits(20)],
                    vec![StructuralTest::Source(WordText::from(name))],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )));
    }
    // 3 clauses: kind 10 -> first step RootFact(StaticName)
    for name in ["foo_ident", "bar_ident", "baz_ident"] {
        plans.push(simple_plan(node_shape(
            vec![KindBits(10)],
            vec![StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from(name)),
            }],
            Vec::new(),
            CaptureMode::Project,
        )));
    }
    // 2 clauses: kind 11 -> first step Child Absent Node AnyOrMulti([20, 21])
    for name in ["guard_alpha", "guard_beta"] {
        plans.push(simple_plan(node_shape(
            vec![KindBits(11)],
            vec![StructuralTest::Source(WordText::from(name))],
            vec![edge(
                Navigation::Child,
                Seal::Absent,
                node_shape(
                    vec![KindBits(20), KindBits(21)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )));
    }
    // 2 clauses: kind 12 -> RootTextOrOp
    for name in ["lit_alpha", "lit_beta"] {
        plans.push(simple_plan(node_shape(
            vec![KindBits(12)],
            vec![StructuralTest::Source(WordText::from(name))],
            Vec::new(),
            CaptureMode::Project,
        )));
    }
    // 1 singleton clause on kind 13: MUST NOT appear in shared_prefix_groups (clause_count < 2).
    plans.push(simple_plan(node_shape(
        vec![KindBits(13)],
        Vec::new(),
        vec![edge(
            Navigation::Field(FieldCode(2)),
            Seal::Exists,
            node_shape(
                vec![KindBits(20)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        )],
        CaptureMode::Project,
    )));
    plans
}

#[test]
fn shared_prefix_groups_reports_exact_top_groups_and_excludes_singletons()
-> Result<(), DirectTestError> {
    let plans = build_shared_prefix_fixture_plans();
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], verbatim_caps(), &plans)?;

    let expected = vec![
        SharedPrefixGroup {
            root_kind: KindBits(10),
            first_step: FirstStepSignature::Edge {
                navigation: Navigation::Field(FieldCode(1)),
                seal: Seal::Exists,
                target_element: MatchElement::Node,
                target_kind: TargetKindSummary::Single(KindBits(20)),
            },
            clause_count: Count(4),
        },
        SharedPrefixGroup {
            root_kind: KindBits(10),
            first_step: FirstStepSignature::RootFact(SyntaxProperty::StaticName),
            clause_count: Count(3),
        },
        SharedPrefixGroup {
            root_kind: KindBits(11),
            first_step: FirstStepSignature::Edge {
                navigation: Navigation::Child,
                seal: Seal::Absent,
                target_element: MatchElement::Node,
                target_kind: TargetKindSummary::AnyOrMulti,
            },
            clause_count: Count(2),
        },
        SharedPrefixGroup {
            root_kind: KindBits(12),
            first_step: FirstStepSignature::RootTextOrOp,
            clause_count: Count(2),
        },
    ];
    assert_eq!(
        program.profile.shared_prefix_groups.as_ref(),
        expected.as_slice()
    );
    Ok(())
}

#[test]
fn screen_summary_reports_exact_all_screened_lanes_and_regex_chunks() -> Result<(), DirectTestError>
{
    let plans = vec![
        // Primary multi-needle AC chunk needles (len >= 4).
        simple_plan(node_shape(
            vec![KindBits(10)],
            vec![StructuralTest::Source(WordText::from("alpha_call"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        simple_plan(node_shape(
            vec![KindBits(10)],
            vec![StructuralTest::Source(WordText::from("beta_call"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        // Short high-value literal (len <= 3 with '_') -> secondary single-needle finder lane.
        simple_plan(node_shape(
            vec![KindBits(11)],
            vec![StructuralTest::Source(WordText::from("a_"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        // General whole-file regex screen on a Token root (no high-value fixed literal prefix).
        simple_plan(token_shape(
            vec![KindBits(50)],
            vec![StructuralTest::Matches(WordText::from("[a-z]{2}[0-9]{3}"))],
            CaptureMode::Project,
        )),
        // Case-insensitive ASCII word alternation on a Token root -> CI chunk.
        simple_plan(token_shape(
            vec![KindBits(51)],
            vec![StructuralTest::Matches(WordText::from(
                "(?i)(?:dangerword|hazardword)",
            ))],
            CaptureMode::Project,
        )),
    ];
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], verbatim_caps(), &plans)?;
    let summary = program.profile.screen_summary;

    assert_eq!(summary.screened_clauses, Count(5));
    assert_eq!(summary.unscreened_clauses, Count(0));
    assert_eq!(summary.literal_lanes, Count(3));
    assert_eq!(summary.literal_chunks, Count(1));
    assert_eq!(summary.literal_single_bytes, Count(0));
    assert_eq!(summary.literal_finders, Count(1));
    assert_eq!(summary.general_regex_chunks, Count(0));
    assert_eq!(summary.general_regex_patterns, Count(1));
    assert_eq!(summary.ci_regex_chunks, Count(1));
    assert_eq!(summary.pruned_literal_clauses, Count(0));
    assert_eq!(summary.lazy_recovered_clauses, Count(0));
    assert_eq!(summary.pruned_regex_clauses, Count(0));
    assert_eq!(summary.pruned_literal_groups, Count(0));
    assert_eq!(summary.pruned_regex_refs, Count(0));
    Ok(())
}

#[test]
fn screen_summary_reports_exact_unscreened_pack_pruner_counts() -> Result<(), DirectTestError> {
    let plans = vec![
        // Clause 0: unscreened node kind 10 -> puts kind 10 into partial coverage and triggers UnscreenedPackPruner.
        simple_plan(node_shape(
            vec![KindBits(10)],
            Vec::new(),
            Vec::new(),
            CaptureMode::Project,
        )),
        // Clause 1: kind 10 with root source literal -> fully text-indexed in trie -> literal screen pruned.
        simple_plan(node_shape(
            vec![KindBits(10)],
            vec![StructuralTest::Source(WordText::from("pruned_word"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        // Clause 2: kind 10 with root source literal -> second literal clause pruned.
        simple_plan(node_shape(
            vec![KindBits(10)],
            vec![StructuralTest::Source(WordText::from("second_pruned"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        // Clause 3: kind 10 with a Token child carrying a CI ASCII regex screen (`compile_pos_regex_positive`).
        // Preserved when unscreened clauses do not require tokens; pruned once an unscreened clause requires tokens.
        simple_plan(node_shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![edge(
                Navigation::Child,
                Seal::Exists,
                token_shape(
                    vec![KindBits(50)],
                    vec![StructuralTest::Matches(WordText::from(
                        "(?i)(?:dangerword|hazardword)",
                    ))],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )),
        // Clause 4: kind 11 has ONLY screened clauses (whole-kind screened!) -> survives UnscreenedPackPruner.
        simple_plan(node_shape(
            vec![KindBits(11)],
            vec![StructuralTest::Source(WordText::from("kept_whole_kind"))],
            Vec::new(),
            CaptureMode::Project,
        )),
    ];
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], verbatim_caps(), &plans)?;
    let summary = program.profile.screen_summary;

    // Pre-pruning profile records 4 screened + 1 unscreened.
    assert_eq!(program.profile.screened_clauses, Count(4));
    assert_eq!(program.profile.unscreened_clauses, Count(1));

    // Post-pruning summary records exact pruner actions:
    // Clauses 1 & 2 had their literal screens pruned; Clause 3 kept its CI regex screen because
    // it needs tokens while unscreened Clause 0 does not; Clause 4 is whole-kind screened on kind 11.
    assert_eq!(summary.pruned_literal_clauses, Count(2));
    assert_eq!(summary.pruned_literal_groups, Count(2));
    assert_eq!(summary.lazy_recovered_clauses, Count(0));
    assert_eq!(summary.pruned_regex_clauses, Count(0));
    assert_eq!(summary.pruned_regex_refs, Count(0));
    assert_eq!(summary.screened_clauses, Count(2));
    assert_eq!(summary.unscreened_clauses, Count(3));
    assert_eq!(summary.literal_lanes, Count(1));
    assert_eq!(summary.literal_chunks, Count(1));
    assert_eq!(summary.ci_regex_chunks, Count(1));

    // Now add an unscreened token-needing clause on kind 10 so pack_needs.tokens is Raised:
    // Clause 3's CI regex screen is now pruned too!
    let mut plans_with_tok_unscreened = plans;
    plans_with_tok_unscreened.push(simple_plan(node_shape(
        vec![KindBits(10)],
        Vec::new(),
        vec![edge(
            Navigation::Child,
            Seal::Exists,
            token_shape(vec![KindBits(50)], Vec::new(), CaptureMode::Local),
        )],
        CaptureMode::Project,
    )));
    let prog_tok =
        compiler.compile_with_capabilities(&[], verbatim_caps(), &plans_with_tok_unscreened)?;
    let sum_tok = prog_tok.profile.screen_summary;
    assert_eq!(sum_tok.pruned_literal_clauses, Count(2));
    assert_eq!(sum_tok.pruned_literal_groups, Count(2));
    assert_eq!(sum_tok.pruned_regex_clauses, Count(1));
    assert_eq!(sum_tok.pruned_regex_refs, Count(1));
    assert_eq!(sum_tok.ci_regex_chunks, Count(0));
    assert_eq!(sum_tok.screened_clauses, Count(1));
    assert_eq!(sum_tok.unscreened_clauses, Count(5));
    Ok(())
}
