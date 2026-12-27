//! Pre-parse screening, directory/file gating, grammar closure, and empty-program contract tests.

mod normalization_and_tokens;

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::interface::DirectMatchServicePort;
use super::super::schema::{ExecutionProfile, FileContext, ScreenMode};
use super::harness::{
    DirectTestError, FixtureNode, FixtureProvider, QuietKit, eval_call_plan, make_exec,
    run_fixture_plans, sample_provider, sparse_grammar_fixture,
};
use crate::direct_walk::schema::WalkAction;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{
    ByteSpan, FieldCode, GrammarClosure, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, OrBranches, StructuralMatch,
    StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

#[test]
fn directory_and_file_gating_and_literal_screen_skip_parsing_completely() {
    let compiler = compiler::factory::new(QuietKit);
    let plan = eval_call_plan("^src/app/", EmissionPolicy::Unconditional);
    let program = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &[plan])
        .expect("compile");

    let provider = sample_provider(SyntaxAcceptance::Accepted);
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();

    assert_eq!(
        exec.enter_directory(&program, NameText::from("tests/unit")),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        exec.enter_directory(&program, NameText::from("src/apple")),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        exec.enter_directory(&program, NameText::from("src/app/sub")),
        Ok(WalkAction::Descend)
    );

    let source = b"// disable-next-line r\neval((x));\n";
    let wrong_path = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("other/foo.ts"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(wrong_path, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let missing_literal = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/app/foo.ts"),
            ByteSlice::from(b"foo(x);\n".as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(missing_literal, Vec::new());
    assert_eq!(provider.parses.get(), 0);

    let matched = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/app/foo.ts"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(provider.parses.get(), 1);
    assert_eq!(provider.fact_calls.get(), 1);
    assert_eq!(provider.comment_calls.get(), 0);
    assert_eq!(provider.directive_calls.get(), 0);
    assert_eq!(matched.len(), 1);
    assert_eq!(
        (matched[0].rule.0, matched[0].start.0, matched[0].end.0),
        (0, 23, 32)
    );

    // Top-level regex alternation MUST NOT prune alternate directory branches!
    let alt_plan = eval_call_plan("^src/app/|^tests/", EmissionPolicy::Unconditional);
    let alt_prog = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &[alt_plan])
        .expect("compile");
    assert_eq!(
        exec.enter_directory(&alt_prog, NameText::from("tests/unit")),
        Ok(WalkAction::Descend)
    );
}

#[test]
fn grammar_closure_prunes_unreachable_subtrees() {
    let compiler = compiler::factory::new(QuietKit);
    // Kind 1 (Root) cannot reach Kind 99 -> descend[1] == SkipSubtree.
    let grammar = vec![
        GrammarClosure {
            root: 0,
            children: vec![],
            descendants: vec![],
        },
        GrammarClosure {
            root: 1,
            children: vec![2],
            descendants: vec![2, 3],
        },
    ];
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(99)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let program = compiler
        .compile_with_capabilities(&grammar, super::harness::test_caps(), &[plan])
        .expect("compile");
    assert_eq!(
        program.body.clauses[0].descend_bits.0[0] & (1_u64 << 1_u32),
        0
    );
}

#[test]
fn regex_screen_preserves_word_boundary_and_nested_class_token_matches() {
    let source = b"debugger;";
    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(9),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(50),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(8),
                    end: Offset(9),
                },
                significance: TokenSignificance::Significant,
            },
        )],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(50)],
                tests: vec![StructuralTest::Matches(String::from(r"^\B[;]$").into())],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &[plan])
        .expect("compile");
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/a.ts"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (8, 9));
}

#[test]
fn token_root_prunes_when_has_token_kind_is_lowered() {
    let source = b"abc";
    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(3),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(77)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler
        .compile_with_capabilities(&[], super::harness::test_caps(), &[plan])
        .expect("compile");
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("src/b.ts"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )
        .expect("execute")
        .hits;
    assert_eq!(hits.len(), 0);
}

fn single_token_fixture() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
            },
            children: vec![],
            fact_name: None,
            fact_number: None,
        }],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(60),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
                significance: TokenSignificance::Significant,
            },
        )],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn byte_guard_inner_concat_hir_and_root_end_bound_prune_before_work() -> Result<(), DirectTestError>
{
    let provider = single_token_fixture();
    let token_match_plan = |pattern: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(60)],
                tests: vec![StructuralTest::Matches(WordText::from(pattern.to_owned()))],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let ws_plan = token_match_plan("[\x0b\x0c\u{00a0}]");
    let ascii_hits = run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&ws_plan),
        "a.ts",
        b"abcdef",
    )?;
    assert_eq!(ascii_hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    let nbsp_hits = run_fixture_plans(
        &provider,
        &[],
        &[ws_plan],
        "b.ts",
        "ab\u{00a0}cd".as_bytes(),
    )?;
    assert_eq!(nbsp_hits.len(), 1);
    assert_eq!(provider.parses.get(), 1);

    provider.parses.set(0);
    let escape_plan = token_match_plan(r"(?:\\)*(\\[89])");
    let miss_hits = run_fixture_plans(
        &provider,
        &[],
        std::slice::from_ref(&escape_plan),
        "c.ts",
        b"abcdef",
    )?;
    assert_eq!(miss_hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    let hit_esc = run_fixture_plans(&provider, &[], &[escape_plan], "d.ts", b"ab\\8cd")?;
    assert_eq!(hit_esc.len(), 1);
    assert_eq!(provider.parses.get(), 1);

    let bound_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::End),
                comparison: Comparison::AtMost,
                right: MatchValue::Number(4_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let bound_hits = run_fixture_plans(&provider, &[], &[bound_plan], "e.ts", b"abcdef")?;
    assert_eq!(bound_hits.len(), 0);
    Ok(())
}

#[test]
fn file_only_or_groups_reject_pre_parse_with_zero_facts() -> Result<(), DirectTestError> {
    let dormant_provider = sparse_grammar_fixture();
    let file_or_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            }],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("src/a.ts".to_owned())),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("src/b.ts".to_owned())),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let dormant_hits = run_fixture_plans(
        &dormant_provider,
        &[],
        std::slice::from_ref(&file_or_plan),
        "src/other.ts",
        b"abc",
    )?;
    assert_eq!(dormant_hits.len(), 0);
    assert_eq!(dormant_provider.parses.get(), 0);
    assert_eq!(dormant_provider.fact_calls.get(), 0);

    let compiler = compiler::factory::new(QuietKit);
    let program =
        compiler.compile_with_capabilities(&[], super::harness::test_caps(), &[file_or_plan])?;
    let static_profile = &program.profile;
    assert_eq!(static_profile.rules, Count(1));
    assert_eq!(static_profile.clauses, Count(1));
    assert_eq!(static_profile.screened_clauses, Count(1));
    assert_eq!(static_profile.unscreened_clauses, Count(0));

    let exec = make_exec(&dormant_provider);
    let mut scratch = exec.new_scratch();
    let mut run_profile = ExecutionProfile::from(&program);
    let hits = exec
        .execute_profiled(
            &mut scratch,
            &program,
            FileContext::from("src/other.ts"),
            ByteSlice::from(b"abc".as_slice()),
            &mut run_profile,
        )?
        .hits;
    assert_eq!(hits.len(), 0);
    assert_eq!(run_profile.files_seen, Count(1));
    assert_eq!(run_profile.files_screened_out, Count(1));
    assert_eq!(run_profile.files_parsed, Count(0));
    Ok(())
}

#[test]
fn ordered_file_or_groups_reject_pre_parse_with_zero_facts() -> Result<(), DirectTestError> {
    let provider = sparse_grammar_fixture();
    let ordered_file_or = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            }],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Less,
                    right: MatchValue::Bytes(WordText::from("a".to_owned())),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::File),
                    comparison: Comparison::Greater,
                    right: MatchValue::Bytes(WordText::from("z".to_owned())),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = run_fixture_plans(&provider, &[], &[ordered_file_or], "mid.ts", b"abc")?;
    assert_eq!(hits.len(), 0);
    assert_eq!(provider.parses.get(), 0);
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

fn check(subject: &impl DirectMatchServicePort) {
    let comp = compiler::factory::new(QuietKit);
    let program = comp
        .compile_with_capabilities(&[], super::harness::test_caps(), &[])
        .expect("empty program compiles");
    let mut scratch = subject.new_scratch();
    assert_eq!(
        subject.enter_directory(&program, "src".into()),
        Ok(WalkAction::Descend)
    );
    let empty = subject
        .execute(
            &mut scratch,
            &program,
            "src/lib.rs".into(),
            ByteSlice::from(&b""[..]),
            ScreenMode::Screened,
        )
        .expect("execute empty");
    assert_eq!(empty.hits, Vec::new());
    let mut profile = ExecutionProfile::from(&program);
    let profiled = subject
        .execute_profiled(
            &mut scratch,
            &program,
            "src/lib.rs".into(),
            ByteSlice::from(&b""[..]),
            &mut profile,
        )
        .expect("execute_profiled empty");
    assert_eq!(profiled.hits, Vec::new());
    let diagnosed = subject
        .execute(
            &mut scratch,
            &program,
            "src/lib.rs".into(),
            ByteSlice::from(&b""[..]),
            ScreenMode::Diagnosed,
        )
        .expect("execute diagnosed empty");
    assert_eq!(diagnosed.hits, Vec::new());
    assert_eq!(diagnosed.diagnostics, Vec::new());
}

#[test]
fn direct_match_service_contract_handles_empty_program() {
    let provider = sparse_grammar_fixture();
    check(&make_exec(&provider));
}

#[test]
fn two_level_teddy_literal_screen_matches_across_sub_chunks_and_overlaps()
-> Result<(), DirectTestError> {
    use super::super::concepts::screener::interface::ScreenerServicePort as _;
    use super::super::concepts::{evaluator, flow_reachability, screener};
    use super::super::schema::SourceBytes;

    // Build 20 distinct long literal plans (>= 2 sub-chunks of 8 in one 32-needle chunk).
    let words: Vec<String> = (0_usize..20_usize)
        .map(|idx| format!("needle_word_{idx:02}"))
        .collect();
    let plans: Vec<MatchPlan> = words
        .iter()
        .map(|word| MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    element: MatchElement::Token,
                    kinds: vec![KindBits(1)],
                    tests: vec![StructuralTest::Source(WordText::from(word.clone()))],
                    capture: CaptureMode::Project,
                    edges: vec![],
                    line_spatial: LineSpatialFilter::Any,
                },
                extent: MatchExtent::Single,
                conditions: vec![],
                or_groups: vec![],
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: vec![],
        })
        .collect();
    let comp = compiler::factory::new(QuietKit);
    let prog = comp.compile_with_capabilities(&[], super::harness::test_caps(), &plans)?;
    assert_eq!(prog.profile.screen_summary.literal_chunks, Count(1));

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let scr = screener::factory::new(eval, QuietKit);
    let mut scr_scratch = scr.new_scratch();

    // Miss file rejects all 20 clauses on chunk-level Teddy.
    assert_eq!(
        scr.screen_file(
            &mut scr_scratch,
            &prog,
            FileContext::from("miss.py"),
            SourceBytes(b"plain text"),
        ),
        ryo_language::Flag::Lowered
    );

    // Hit in sub-chunk 0 and sub-chunk 2 (sub-chunk 1 completely absent).
    let hay = b"prefix needle_word_01 middle needle_word_18 suffix";
    assert_eq!(
        scr.screen_file(
            &mut scr_scratch,
            &prog,
            FileContext::from("hit.py"),
            SourceBytes(hay),
        ),
        ryo_language::Flag::Raised
    );
    let admitted = scr.active_view(&scr_scratch).admitted;
    assert_eq!(admitted.len(), 20);
    for (idx, &flag) in admitted.iter().enumerate() {
        let expected = if idx == 1 || idx == 18 {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        };
        assert_eq!(flag, expected, "unexpected admission for clause {idx}");
    }
    Ok(())
}

#[test]
fn two_level_teddy_chunk_disjunction_matches_second_needle_after_first_probe()
-> Result<(), DirectTestError> {
    use super::super::concepts::screener::interface::ScreenerServicePort as _;
    use super::super::concepts::{evaluator, flow_reachability, screener};
    use super::super::schema::SourceBytes;

    // Single clause requiring ANY of ["AddInt32", "AddUint64"] in one Teddy literal chunk.
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                capture: CaptureMode::Project,
                edges: vec![],
                line_spatial: LineSpatialFilter::Any,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::Text),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("AddInt32".to_owned())),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(Count(0), MatchProperty::Text),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("AddUint64".to_owned())),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let comp = compiler::factory::new(QuietKit);
    let prog = comp.compile_with_capabilities(&[], super::harness::test_caps(), &[plan])?;
    assert_eq!(prog.profile.screen_summary.literal_chunks, Count(1));

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let scr = screener::factory::new(eval, QuietKit);
    let mut scr_scratch = scr.new_scratch();

    // Haystack contains ONLY the second disjunct ("AddUint64"). Checking the first needle
    // scans the chunk and marks both checked_bits and present_bits for "AddUint64"; probing
    // the second needle must observe present_bits == 1 rather than returning Lowered.
    assert_eq!(
        scr.screen_file(
            &mut scr_scratch,
            &prog,
            FileContext::from("a.go"),
            SourceBytes(b"u = atomic.AddUint64(&u, 1)\n"),
        ),
        ryo_language::Flag::Raised
    );
    assert_eq!(
        scr.active_view(&scr_scratch).admitted,
        &[ryo_language::Flag::Raised]
    );
    Ok(())
}
