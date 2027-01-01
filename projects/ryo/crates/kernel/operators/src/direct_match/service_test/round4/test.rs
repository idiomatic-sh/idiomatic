//! Round 4 executable regression proofs for R4-P0-01, R4-P0-02, R4-P0-08, R2-P0-01/14, and R3-P0-02.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::errors::DirectCompileError;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{ExecutionProfile, FileContext};
use super::super::super::types::DirectExtractPlan;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureProvider, QuietKit,
};
use crate::compare::schema::{
    CompiledExtractColumn, CompiledExtractSpec, EvalCell, ExtractProgram, ExtractRelationHeader,
    ExtractedRow, ExtractedRowList,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{Count, FieldCode, KindBits, SyntaxAcceptance};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use std::cell::Cell;

#[test]
fn r4_p0_01_exact_line_token_dispatch_matches_flat_and_ast_owned_tokens()
-> Result<(), DirectTestError> {
    // R4-P0-01 counterexample: `match s: token string where s.start_line = 2; emit s;`
    // over `"pass\n'x'"` MUST emit `[5, 8)` for BOTH flat token roots and AST-owned token roots.
    let compiler = compiler::factory::new(QuietKit);
    let flat_token_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(7)],
                tests: vec![StructuralTest::Line(Count(2))],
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
    let ast_owned_token_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(7)],
                tests: vec![StructuralTest::Line(Count(2))],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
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
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[flat_token_plan, ast_owned_token_plan],
    )?;
    assert!(!prog.body.flat_token_dispatch[7].exact_line.map.is_empty());
    assert!(!prog.body.node_token_dispatch[7].exact_line.map.is_empty());

    let src = b"pass\n'x'";
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 8, vec![1]),
            harness::make_node(2, 0, 5, 8, Vec::new()),
        ],
        tokens: vec![(
            1,
            SyntaxToken {
                kind: KindBits(7),
                field: FieldCode(0),
                significance: TokenSignificance::Significant,
                span: harness::span(5, 8),
            },
        )],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let hits = super::super::harness::fixtures::run_screened(&provider, &prog, "tok_line.py", src)?;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 5, 8), (1, 5, 8)]);
    Ok(())
}

#[test]
fn r4_p0_02_file_capture_first_emits_only_earliest_and_honors_tree_exclusion()
-> Result<(), DirectTestError> {
    // R4-P0-02a: `match f: file where f.capture = "(x)"; emit first(f);` over `"xx"` -> ONLY `[0, 1)`.
    let compiler = compiler::factory::new(QuietKit);
    let file_first_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Capture(WordText::from("(x)"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::First,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    // R4-P0-02b: File hit on rule 1 excluded by a tree-side `Exclude` clause on the same rule.
    let file_excluded_by_tree_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from("xx"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Exclude(Count(0)),
            suppression: EmissionPolicy::Unconditional,
        }],
    };
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[file_first_plan, file_excluded_by_tree_plan],
    )?;
    let src = b"xx";
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 2, Vec::new())],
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
        .execute(&prog, FileContext::from("xx.py"), ByteSlice::from(&src[..]))?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 0, 1)]);
    Ok(())
}

#[test]
fn r4_p0_08_screened_invalid_file_during_extract_never_fabricates_accepted()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let make_screened = |lit: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Source(WordText::from(lit))],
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
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[make_screened("NEVER_PRESENT_MATCH")],
    )?;
    let ext_direct = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[make_screened("NEVER_PRESENT_EXTRACT")],
    )?;
    let extract_prog = ExtractProgram {
        direct: ext_direct,
        relations: Box::new([ExtractRelationHeader {
            name: Box::from("r"),
            columns: Box::new([Box::from("c")]),
        }]),
        specs: Box::new([CompiledExtractSpec {
            relation_index: 0,
            columns: Box::new([CompiledExtractColumn {
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Read(Count(0), MatchProperty::Text)),
                regexes: Box::new([]),
                reads: Box::new([]),
            }]),
        }]),
    };

    let invalid_src = b"def broken(:\n";
    let rejected_provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 13, Vec::new())],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&rejected_provider);
    let mut rows: Vec<ExtractedRow> = Vec::new();
    let outcome = exec.execute_and_extract(
        &prog,
        DirectExtractPlan::Extract {
            program: &extract_prog,
            rows: &mut rows,
        },
        FileContext::from("invalid.py"),
        ByteSlice::from(&invalid_src[..]),
    )?;
    assert_eq!(rejected_provider.parses.get(), 1);
    assert_eq!(outcome.acceptance, SyntaxAcceptance::Rejected);
    assert_eq!(outcome.hits.len(), 0);
    assert_eq!(rows.len(), 0);
    let mut err_rows = ExtractedRowList(Vec::new());
    assert_eq!(
        exec.extract_rows(
            &extract_prog,
            FileContext::from("invalid.py"),
            ByteSlice::from(&invalid_src[..]),
            &mut err_rows,
        ),
        Err(WalkError::Rejected)
    );
    Ok(())
}

#[test]
fn extract_file_guard_miss_skips_parse_while_matching_file_extracts() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    let empty_prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[],
    )?;
    let guarded_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::File),
                comparison: Comparison::Glob,
                right: MatchValue::Bytes(WordText::from("src/**/*.src")),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let ext_direct = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[guarded_plan],
    )?;
    let extract_prog = ExtractProgram {
        direct: ext_direct,
        relations: Box::new([ExtractRelationHeader {
            name: Box::from("r"),
            columns: Box::new([Box::from("c")]),
        }]),
        specs: Box::new([CompiledExtractSpec {
            relation_index: 0,
            columns: Box::new([CompiledExtractColumn {
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Read(Count(0), MatchProperty::Text)),
                regexes: Box::new([]),
                reads: Box::new([]),
            }]),
        }]),
    };

    // Out-of-scope file fails file guards and must skip `open_tree` completely.
    let other_src = b"[section]\nname = \"demo\"\n";
    let rejecting_provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 24, Vec::new())],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec_skip = harness::make_exec(&rejecting_provider);
    let mut skipped_rows: Vec<ExtractedRow> = Vec::new();
    let skip_outcome = exec_skip.execute_and_extract(
        &empty_prog,
        DirectExtractPlan::Extract {
            program: &extract_prog,
            rows: &mut skipped_rows,
        },
        FileContext::from("manifest.cfg"),
        ByteSlice::from(&other_src[..]),
    )?;
    assert_eq!(rejecting_provider.parses.get(), 0);
    assert_eq!(skip_outcome.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(skipped_rows.len(), 0);

    let mut direct_rows = ExtractedRowList(Vec::new());
    exec_skip.extract_rows(
        &extract_prog,
        FileContext::from("manifest.cfg"),
        ByteSlice::from(&other_src[..]),
        &mut direct_rows,
    )?;
    assert_eq!(rejecting_provider.parses.get(), 0);
    assert_eq!(direct_rows.0.len(), 0);
    drop(exec_skip);

    // In-scope file passes file guards, parses once, and extracts its row.
    let matched_src = b"foo";
    let matching_provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 3, vec![1]),
            harness::make_leaf_node(2, 0, 0, 3, "foo"),
        ],
        acceptance: SyntaxAcceptance::Accepted,
        ..rejecting_provider
    };
    let mut exec_match = harness::make_exec(&matching_provider);
    let mut matched_rows: Vec<ExtractedRow> = Vec::new();
    let match_outcome = exec_match.execute_and_extract(
        &empty_prog,
        DirectExtractPlan::Extract {
            program: &extract_prog,
            rows: &mut matched_rows,
        },
        FileContext::from("src/item.src"),
        ByteSlice::from(&matched_src[..]),
    )?;
    assert_eq!(matching_provider.parses.get(), 1);
    assert_eq!(match_outcome.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(matched_rows.len(), 1);
    assert_eq!(
        matched_rows[0].row.cells[0],
        EvalCell::Text(Box::from("foo"))
    );
    Ok(())
}

fn build_token_stream_fixture(count: usize) -> (Vec<u8>, FixtureProvider) {
    let mut src = Vec::new();
    let mut tokens = Vec::with_capacity(count);
    for idx in 0_usize..count {
        let start = u32::try_from(src.len()).unwrap_or(0);
        if idx < 16 {
            src.extend_from_slice(format!("hit_{idx:02}").as_bytes());
        } else {
            src.extend_from_slice(format!("miss_{idx:03}").as_bytes());
        }
        let end = u32::try_from(src.len()).unwrap_or(0);
        src.push(b' ');
        tokens.push((
            0,
            SyntaxToken {
                kind: KindBits(10),
                field: FieldCode(0),
                significance: TokenSignificance::Significant,
                span: harness::span(start, end),
            },
        ));
    }
    let total_len = u32::try_from(src.len()).unwrap_or(0);
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, total_len, Vec::new())],
        tokens,
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    (src, provider)
}

#[test]
fn r2_p0_01_r3_p0_02_same_kind_token_dispatch_bounds_work() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut disc_plans = Vec::with_capacity(16);
    for idx in 0_usize..16_usize {
        disc_plans.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Token,
                    kinds: vec![KindBits(10)],
                    tests: vec![StructuralTest::Source(WordText::from(format!(
                        "hit_{idx:02}"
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
        });
    }
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &disc_plans,
    )?;
    assert_eq!(prog.body.flat_token_dispatch[10].kind_only.len(), 0);

    let (src, provider) = build_token_stream_fixture(400);
    let mut exec = harness::make_exec(&provider);
    let mut profile = ExecutionProfile::from(&prog);
    let hits = exec
        .execute_profiled(
            &prog,
            FileContext::from("bounded.rs"),
            ByteSlice::from(&*src),
            &mut profile,
        )?
        .hits;
    assert_eq!(hits.len(), 16);
    assert_eq!(profile.anchor_dispatches.0, 16);

    let wild_tok_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Source(WordText::from("hit_00"))],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(1)],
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
    let wild_prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[wild_tok_plan],
    )?;
    let wild_hits = exec
        .execute(
            &wild_prog,
            FileContext::from("wild.rs"),
            ByteSlice::from(&*src),
        )?
        .hits;
    assert_eq!(wild_hits.len(), 1);
    assert_eq!((wild_hits[0].start.0, wild_hits[0].end.0), (0, 6));
    Ok(())
}

#[test]
fn r2_p0_01_unindexed_same_kind_token_fanout_is_rejected_at_compile_time() {
    let compiler = compiler::factory::new(QuietKit);
    let mut unindexed_same_kind = Vec::with_capacity(12);
    for _ in 0_usize..12_usize {
        unindexed_same_kind.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Token,
                    kinds: vec![KindBits(10)],
                    tests: Vec::new(),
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
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                super::super::harness::fixtures::test_caps(),
                &unindexed_same_kind
            )
            .err(),
        Some(DirectCompileError::UnindexableClause)
    );
}

#[test]
fn r2_p0_14_audit_comments_uses_shared_evaluator_between_execute_and_extract()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let directive = r"^\s*(?P<same>disable-line)(?:\s+(?P<list>.*?))?$";
    let entry = "(?P<name>[a-z]+)";
    let audit_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::AuditComments {
                rules: Box::new([WordText::from("unused")]),
                directive: WordText::from(directive),
                entry: WordText::from(entry),
            },
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[audit_plan],
    )?;
    let extract_prog = ExtractProgram {
        direct: prog.clone(),
        relations: Box::new([ExtractRelationHeader {
            name: Box::from("audits"),
            columns: Box::new([Box::from("start")]),
        }]),
        specs: Box::new([CompiledExtractSpec {
            relation_index: 0,
            columns: Box::new([CompiledExtractColumn {
                cell_type: CompareCellType::Number,
                expr: ExtractExpr::Scalar(MatchValue::Read(Count(0), MatchProperty::Start)),
                regexes: Box::new([]),
                reads: Box::new([]),
            }]),
        }]),
    };

    let src = b"ok # disable-line ghost\n";
    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 24, Vec::new())],
        tokens: Vec::new(),
        comments: vec![RawComment {
            span: harness::span(3, 23),
            body: harness::span(4, 23),
        }],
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
            FileContext::from("audit.py"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let mut rows = ExtractedRowList(Vec::new());
    exec.extract_rows(
        &extract_prog,
        FileContext::from("audit.py"),
        ByteSlice::from(&src[..]),
        &mut rows,
    )?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (3, 23));
    assert_eq!(rows.0.len(), 1);
    assert_eq!(rows.0[0].row.cells.as_ref(), &[EvalCell::Number(3)]);
    Ok(())
}
