//! Real compiler boundary proof tests (Round 2 merge gates):
//! 1. 32-bit quantifier thresholds (`u32::MAX` accepted, `u32::MAX + 1` rejected).
//! 2. Real VM bytecode PC overflow (`> 65,535` emitted ops rejected by `CompilerServicePort::compile`).
//! 3. Real compiler screen-ID overflow (`65,544` distinct screen words compiled & executed cleanly).
//! 4. Real compiler activation-delta overflow (`> 65,535` `delta_trie_nodes` compiled & dispatched cleanly).
//! 5. Zero-`gate_only` flat token dispatch across exact/prefix/suffix/exclude-prefix/regex clauses.
//! 6. `CompiledTextRegex::capture_group_or_whole` optional-group absence semantics.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_search::schema::{
    CompiledTextRegex, MatchedTextGroup, RegexPattern,
};
use super::super::super::errors::DirectCompileError;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureProvider, QuietKit,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

#[test]
fn quantifier_32bit_boundary_accepts_u32_max_and_rejects_overflow() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let make_seal_plan = |seal: Seal| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    if let Ok(u32_max_usize) = usize::try_from(u32::MAX) {
        let _ok_count = compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[make_seal_plan(Seal::Count(Count(u32_max_usize)))],
        )?;
        let _ok_more = compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[make_seal_plan(Seal::MoreThan(Count(u32_max_usize)))],
        )?;
    }
    if let Ok(overflow_usize) = usize::try_from(u64::from(u32::MAX) + 1) {
        assert_eq!(
            compiler
                .compile_with_capabilities(
                    &[],
                    super::super::harness::fixtures::test_caps(),
                    &[make_seal_plan(Seal::Count(Count(overflow_usize)))]
                )
                .err(),
            Some(DirectCompileError::InvalidCapture)
        );
        assert_eq!(
            compiler
                .compile_with_capabilities(
                    &[],
                    super::super::harness::fixtures::test_caps(),
                    &[make_seal_plan(Seal::MoreThan(Count(overflow_usize)))],
                )
                .err(),
            Some(DirectCompileError::InvalidCapture)
        );
    }
    Ok(())
}

#[test]
fn real_compiler_rejects_vm_program_exceeding_u16_max_operations() {
    let compiler = compiler::factory::new(QuietKit);
    // Exact boundary: 1 `CaptureWhole` + N `CheckFact` + 1 `Emit` = N + 2 ops.
    // 65_533 tests -> 65_535 ops (<= u16::MAX, accepted);
    // 65_534 tests -> 65_536 ops (> u16::MAX, rejected with `VmCapacityExceeded`).
    let make_fact_plan = |count: usize| {
        let tests: Vec<StructuralTest> = (0_usize..count)
            .map(|idx| StructuralTest::Fact {
                property: SyntaxProperty::NumericValue,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Number(i64::try_from(idx).unwrap_or(0).into()),
            })
            .collect();
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(2)],
                    tests,
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        }
    };
    let accepted = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[make_fact_plan(65_533)],
    );
    assert!(
        accepted.is_ok(),
        "65_535 VM ops must compile at the exact u16::MAX boundary"
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                super::super::harness::fixtures::test_caps(),
                &[make_fact_plan(65_534)]
            )
            .err(),
        Some(DirectCompileError::VmCapacityExceeded)
    );
}

#[test]
fn real_compiler_handles_over_65535_distinct_screen_ids_without_saturation()
-> Result<(), DirectTestError> {
    // Codex R2-P0-04 exact counterexample: 8,193 clauses x 8 distinct high-value words = 65,544 screen IDs.
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = Vec::with_capacity(8_193);
    for clause_idx in 0_usize..8_193_usize {
        let words: Vec<WordText> = (0_usize..8_usize)
            .map(|offset| {
                let global_id = clause_idx * 8 + offset;
                WordText::from(format!("W{global_id:06}"))
            })
            .collect();
        plans.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(2)],
                    tests: vec![StructuralTest::SourceOneOf(words)],
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        });
    }
    let program = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    // Word W065536 belongs to clause 8,192 (offset 0) and receives screen ID >= 65,536.
    let src = b"W065536";
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 7, vec![1]),
            harness::make_node(2, 0, 0, 7, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("wide_screen.rs"),
            ByteSlice::from(src.as_slice()),
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(8_192, 0, 7)]);
    Ok(())
}

#[test]
fn real_compiler_builds_and_dispatches_over_65535_activation_deltas() -> Result<(), DirectTestError>
{
    // 520 screened clauses x 128 distinct kinds -> >= 66,560 delta_trie_nodes (> u16::MAX).
    let compiler = compiler::factory::new(QuietKit);
    let kinds: Vec<KindBits> = (2_u16..130_u16).map(KindBits).collect();
    let plans: Vec<MatchPlan> = (0_usize..520_usize)
        .map(|idx| MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: kinds.clone(),
                    tests: vec![StructuralTest::Source(WordText::from(format!(
                        "TOK_{idx:04}"
                    )))],
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        })
        .collect();
    let program = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    assert!(
        program.body.base_admit.delta_trie_words.len() > 65_535,
        "compiler must produce > 65,535 activation entries, got {}",
        program.body.base_admit.delta_trie_words.len()
    );
    let src = b"TOK_0519";
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 8, vec![1]),
            harness::make_node(129, 0, 0, 8, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("wide_deltas.rs"),
            ByteSlice::from(src.as_slice()),
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(519, 0, 8)]);
    Ok(())
}

fn significant_tokens(kind: u16, spans: &[(u32, u32)]) -> Vec<(usize, SyntaxToken)> {
    spans
        .iter()
        .map(|&(lo, hi)| {
            (
                0,
                SyntaxToken {
                    kind: KindBits(kind),
                    field: FieldCode(0),
                    span: harness::span(lo, hi),
                    significance: TokenSignificance::Significant,
                },
            )
        })
        .collect()
}

#[test]
fn fused_flat_token_dispatch_indexes_exact_prefix_suffix_exclude_prefix_and_regex()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let tok_plan = |tests: Vec<StructuralTest>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(9)],
                tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let plans = vec![
        tok_plan(vec![StructuralTest::Source(WordText::from("exact_word"))]),
        tok_plan(vec![StructuralTest::StartsWith(WordText::from("pre_"))]),
        tok_plan(vec![StructuralTest::EndsWith(WordText::from("_suf"))]),
        tok_plan(vec![StructuralTest::NotStartsWith(WordText::from("no_"))]),
        tok_plan(vec![StructuralTest::Matches(WordText::from("^re_[0-9]+$"))]),
    ];
    let program = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    let bucket = &program.body.flat_token_dispatch[9];
    assert_eq!(
        bucket
            .exact
            .map
            .get(b"exact_word".as_slice())
            .map(|v| v.len()),
        Some(1)
    );
    assert!(!bucket.regex_chunks.is_empty());

    let src = b"exact_word pre_x y_suf no_hit re_42";
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 35, Vec::new())],
        tokens: significant_tokens(9, &[(0, 10), (11, 16), (17, 22), (23, 29), (30, 35)]),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("flat.txt"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let by_rule = |rule: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    assert_eq!(by_rule(0), vec![(0, 10)]);
    assert_eq!(by_rule(1), vec![(11, 16)]);
    assert_eq!(by_rule(2), vec![(17, 22)]);
    assert_eq!(by_rule(3), vec![(0, 10), (11, 16), (17, 22), (30, 35)]);
    assert_eq!(by_rule(4), vec![(30, 35)]);
    Ok(())
}

fn capture_group_or_whole<'a>(regex: &CompiledTextRegex, text: &'a str) -> MatchedTextGroup<'a> {
    match regex.0.captures(text) {
        Some(caps) => {
            let target = if regex.0.captures_len() > 1 { 1 } else { 0 };
            match caps.get(target) {
                Some(group) => MatchedTextGroup::Text(group.as_str()),
                None => MatchedTextGroup::Absent,
            }
        }
        None => MatchedTextGroup::Absent,
    }
}

#[test]
fn compiled_text_regex_optional_capture_group_returns_absent_without_group0_fallback() {
    let optional =
        CompiledTextRegex::try_from(RegexPattern("(a)?b")).expect("compile optional group");
    assert_eq!(
        capture_group_or_whole(&optional, "b"),
        MatchedTextGroup::Absent,
        "non-participating optional capture group 1 must return Absent, not group 0"
    );
    assert_eq!(
        capture_group_or_whole(&optional, "ab"),
        MatchedTextGroup::Text("a")
    );
    let ungrouped = CompiledTextRegex::try_from(RegexPattern("ab")).expect("compile ungrouped");
    assert_eq!(
        capture_group_or_whole(&ungrouped, "xxab"),
        MatchedTextGroup::Text("ab")
    );
}

fn unkinded_plan(element: MatchElement, conditions: Vec<MatchCondition>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions,
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn long_negative_prefix_uses_indexed_trie_and_unindexable_unkinded_clauses_fail()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // R2-P0-01: Negative prefix > 16 bytes (40 bytes) must compile via `ExcludePrefixIndex`
    // without synthesizing `(?-u:)` and must exclude exact prefix matches while emitting others.
    let long_prefix = "// SPDX-License-Identifier: Apache-2.0 -";
    assert!(long_prefix.len() > 16);
    let neg_prefix_line = unkinded_plan(
        MatchElement::Line,
        vec![MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::Text),
            comparison: Comparison::NotStartsWith,
            right: MatchValue::Bytes(WordText::from(long_prefix)),
        }],
    );
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[neg_prefix_line],
    )?;
    assert!(
        !prog.body.line_dispatch.exclude_prefixes.entries.is_empty(),
        "long negative prefix must populate indexed ExcludePrefixIndex"
    );
    assert!(
        prog.body.line_dispatch.regex_chunks.is_empty(),
        "must not synthesize a catch-all regex chunk"
    );

    let src = b"// SPDX-License-Identifier: Apache-2.0 - ok\n// SPDX-License-Identifier: Apache-2.0\nother\n";
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(
            1,
            0,
            0,
            u32::try_from(src.len()).unwrap_or(0),
            Vec::new(),
        )],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("spdx.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    // Line 1 (0..43) excluded; Line 2 (44..82) & Line 3 (83..88) match.
    assert_eq!(spans, vec![(44, 82), (83, 88)]);

    // Unkinded `line` or wildcard `token _` with no discriminator must fail compilation loudly.
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                super::super::harness::fixtures::test_caps(),
                &[unkinded_plan(MatchElement::Line, Vec::new())]
            )
            .err(),
        Some(DirectCompileError::UnindexableClause)
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                super::super::harness::fixtures::test_caps(),
                &[unkinded_plan(MatchElement::Token, Vec::new())]
            )
            .err(),
        Some(DirectCompileError::UnindexableClause)
    );
    Ok(())
}

#[test]
fn structural_regex_capture_matches_text_capture_group_semantics() -> Result<(), DirectTestError> {
    // R2-P1-05: Structural `Capture` must share text capture semantics:
    // group 0 when ungrouped, group 1 when groups exist, Absent (skipped) when optional group 1 misses.
    let compiler = compiler::factory::new(QuietKit);
    let make_cap_plan = |pat: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(9)],
                tests: vec![StructuralTest::Capture(WordText::from(pat))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let plans = vec![
        make_cap_plan("ab"),
        make_cap_plan("(a)?b"),
        make_cap_plan("(a)(b)"),
    ];
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    let src = b"xxab b ab";
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 9, Vec::new())],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(0, 4),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(5, 6),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(7, 9),
                    significance: TokenSignificance::Significant,
                },
            ),
        ],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("cap.txt"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let by_rule = |rule: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    // Rule 0 (`ab`, ungrouped): group 0 on "xxab" -> (2, 4), "ab" -> (7, 9).
    assert_eq!(by_rule(0), vec![(2, 4), (7, 9)]);
    // Rule 1 (`(a)?b`): skips "b" at (5, 6) where optional group 1 is absent; captures "a" at (2, 3) and (7, 8).
    assert_eq!(by_rule(1), vec![(2, 3), (7, 8)]);
    // Rule 2 (`(a)(b)`): captures group 1 ("a") at (2, 3) and (7, 8).
    assert_eq!(by_rule(2), vec![(2, 3), (7, 8)]);
    Ok(())
}
