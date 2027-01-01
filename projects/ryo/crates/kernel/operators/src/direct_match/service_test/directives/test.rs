//! Comment directives, suppression policies, rejected-file behavior, and relocated-span tests.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectProgram, ExecutionProfile, FileContext};
use super::super::super::types::DirectExtractPlan;
use super::super::harness::fixtures::{self as harness, FixtureProvider, QuietKit};
use super::fixtures;
use crate::compare::schema::{
    CompiledExtractColumn, CompiledExtractSpec, ExtractProgram, ExtractRelationHeader,
    ExtractedRowList,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{ProviderCapabilities, RawNameNormalization};
use ryo_relations::table::types::Count;
use std::cell::Cell;

#[test]
fn comment_directive_and_policy_suppression_and_rejected_files() {
    let compiler = compiler::factory::new(QuietKit);
    let plan = harness::eval_call_plan(
        "^src/",
        EmissionPolicy::Comments {
            rules: Box::new([WordText::from("r".to_owned())]),
            directive: WordText::from(
                r"(?s)^\s*(?:(?P<same>disable-line)|(?P<next>disable-next-line)|(?P<disable>disable)|(?P<enable>enable))(?:\s+(?P<list>.*?))?$"
                    .to_owned(),
            ),
            entry: WordText::from(r"(?:^|,)\s*(?P<name>[^,\s]+)\s*".to_owned()),
        },
    );
    let program = compiler
        .compile_with_capabilities(&[], super::super::harness::fixtures::test_caps(), &[plan])
        .expect("compile");
    let source = b"// disable-next-line r\neval((x));\n";

    let provider = harness::sample_provider(SyntaxAcceptance::Accepted);
    let comment_hits =
        harness::run_screened(&provider, &program, "src/a.ts", source).expect("execute");
    assert_eq!(comment_hits, Vec::new());
    assert_eq!(provider.comment_calls.get(), 1);

    let rejected = harness::sample_provider(SyntaxAcceptance::Rejected);
    let mut exec_rej = harness::make_exec(&rejected);
    let plan_unc = harness::eval_call_plan("^src/", EmissionPolicy::Unconditional);
    let prog_unc = compiler
        .compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[plan_unc],
        )
        .expect("compile");
    let rej_result = exec_rej
        .execute(
            &prog_unc,
            FileContext::from("src/a.ts"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("execute surfaces honest rejected acceptance");
    assert_eq!(rej_result.acceptance, SyntaxAcceptance::Rejected);
    assert_eq!(rej_result.hits, Vec::new());
}

#[test]
fn syntax_independent_file_and_line_rules_run_on_rejected_syntax() {
    let compiler = compiler::factory::new(QuietKit);
    let plans = fixtures::build_rejected_syntax_plans();
    let prog = compiler
        .compile_with_capabilities(&[], super::super::harness::fixtures::test_caps(), &plans)
        .expect("compile");

    let provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 22, Vec::new())],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let src = b"broken (\nBADLINE here\n";
    let outcome = exec
        .execute_and_extract(
            &prog,
            DirectExtractPlan::None,
            FileContext::from("bad.txt"),
            ByteSlice::from(&src[..]),
        )
        .expect("execute_and_extract surfaces rejected acceptance with syntax-independent hits");
    assert_eq!(outcome.acceptance, SyntaxAcceptance::Rejected);
    let rules: Vec<usize> = outcome.hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(rules, vec![0, 1]);
    let exec_out = exec
        .execute(
            &prog,
            FileContext::from("bad.txt"),
            ByteSlice::from(&src[..]),
        )
        .expect("execute surfaces rejected acceptance");
    assert_eq!(exec_out.acceptance, SyntaxAcceptance::Rejected);
    assert_eq!(
        exec_out
            .hits
            .iter()
            .map(|hit| hit.rule.0)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let mut profile = ExecutionProfile::empty();
    let prof_out = exec
        .execute_profiled(
            &prog,
            FileContext::from("bad.txt"),
            ByteSlice::from(&src[..]),
            &mut profile,
        )
        .expect("execute_profiled surfaces rejected acceptance");
    assert_eq!(prof_out.acceptance, SyntaxAcceptance::Rejected);
}

#[test]
fn comment_governed_line_rules_reject_invalid_syntax_and_honor_comments_on_accepted_trees() {
    let compiler = compiler::factory::new(QuietKit);
    let comment_line_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("BADLINE".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                rules: Box::new([WordText::from("r".to_owned())]),
                directive: WordText::from(
                    r"^\s*(?P<same>disable-line)(?:\s+(?P<list>.*?))?$".to_owned(),
                ),
                entry: WordText::from("(?P<name>[a-z]+)".to_owned()),
            },
        },
        alternatives: Vec::new(),
    };
    let comment_prog = compiler
        .compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[comment_line_plan],
        )
        .expect("compile");
    let src_with_comment = b"broken (\nBADLINE # disable-line r\nBADLINE keep\n";
    let raw_rejected_provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 47, Vec::new())],
        tokens: Vec::new(),
        comments: vec![RawComment {
            span: harness::span(17, 33),
            body: harness::span(18, 33),
        }],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec_raw = harness::make_exec(&raw_rejected_provider);
    let rej_outcome = exec_raw
        .execute_and_extract(
            &comment_prog,
            DirectExtractPlan::None,
            FileContext::from("bad.py"),
            ByteSlice::from(&src_with_comment[..]),
        )
        .expect("execute_and_extract preserves rejected acceptance with lexical hits");
    assert_eq!(rej_outcome.acceptance, SyntaxAcceptance::Rejected);
    let rej_spans: Vec<(u32, u32)> = rej_outcome
        .hits
        .iter()
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(rej_spans, vec![(34, 46)]);
    let raw_exec = exec_raw
        .execute(
            &comment_prog,
            FileContext::from("bad.py"),
            ByteSlice::from(&src_with_comment[..]),
        )
        .expect("execute preserves rejected acceptance");
    assert_eq!(raw_exec.acceptance, SyntaxAcceptance::Rejected);

    let accepted_provider = FixtureProvider {
        nodes: vec![harness::make_node(1, 0, 0, 47, Vec::new())],
        tokens: Vec::new(),
        comments: vec![RawComment {
            span: harness::span(17, 33),
            body: harness::span(18, 33),
        }],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let hits = harness::run_screened(&accepted_provider, &comment_prog, "ok.py", src_with_comment)
        .expect("accepted tree must execute comment-governed line rule with real comments");
    let spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    assert_eq!(
        spans,
        vec![(34, 46)],
        "line 2 must be suppressed by its real comment while line 3 emits"
    );
}

#[test]
fn synthesized_qualified_name_never_prefilters_out_verbatim_provider() {
    let compiler = compiler::factory::new(QuietKit);
    let qual_plan = MatchPlan {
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
                left: MatchValue::Read(
                    Count(0),
                    MatchProperty::Fact(SyntaxProperty::QualifiedName),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("builtins.print".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let verbatim_caps = ProviderCapabilities {
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        ..super::super::harness::fixtures::test_caps()
    };
    let prog = compiler
        .compile_with_capabilities(&[], verbatim_caps, &[qual_plan])
        .expect("compile");

    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 8, vec![1]),
            harness::make_leaf_node(2, 1, 0, 5, "builtins.print"),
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

    let synthesized_src = b"print(1)";
    let hits = exec
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&synthesized_src[..]),
        )
        .expect("execute synthesized qualified_name")
        .hits;
    assert_eq!(provider.parses.get(), 1);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 5));
}

#[test]
fn distinct_ast_nodes_sharing_relocated_span_preserve_multiplicity() {
    let compiler = compiler::factory::new(QuietKit);
    let clause = MatchClause {
        root: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        conditions: Vec::new(),
        or_groups: Vec::new(),
        extent: MatchExtent::Single,
        suppression: EmissionPolicy::Unconditional,
    };
    let plan = MatchPlan {
        first: clause.clone(),
        alternatives: vec![clause],
    };
    let prog = compiler
        .compile_with_capabilities(&[], super::super::harness::fixtures::test_caps(), &[plan])
        .expect("compile");

    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 20, vec![1, 2]),
            harness::make_node(2, 1, 3, 19, Vec::new()),
            harness::make_node(2, 1, 3, 19, Vec::new()),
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
    let src = b"x: \"[item1, item2]\"\n";
    let hits = exec
        .execute(&prog, FileContext::from("a.py"), ByteSlice::from(&src[..]))
        .expect("execute")
        .hits;
    let got: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    assert_eq!(got, vec![(3, 19), (3, 19)]);
}

fn directive_provider(
    root_end: u32,
    hit_span: (u32, u32),
    comments: Vec<RawComment>,
) -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, root_end, vec![1]),
            harness::make_node(2, 1, hit_span.0, hit_span.1, Vec::new()),
        ],
        tokens: Vec::new(),
        comments,
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

fn directive_audit_plans() -> [MatchPlan; 2] {
    let directive = WordText::from(
        r"^(?:[^\S\r\n]*|.*#[^\S\r\n]*)(?P<span>(?:(?P<disable>disable)|(?P<enable>enable)|(?P<next>next)|(?P<same>same))(?:\[(?P<list>[^\]]*)\])?)\s*$"
            .to_owned(),
    );
    let entry = WordText::from("(?P<name>[a-z0-9]+)".to_owned());
    let rule_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: directive.clone(),
                entry: entry.clone(),
                rules: vec![WordText::from("r1".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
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
                directive,
                entry,
                rules: vec![WordText::from("audit".to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    };
    [rule_plan, audit_plan]
}

#[test]
fn comment_directives_enforce_standalone_audit_leader_and_bracket_lines() {
    let compiler = compiler::factory::new(QuietKit);
    let plans = directive_audit_plans();
    let prog = compiler
        .compile_with_capabilities(&[], super::super::harness::fixtures::test_caps(), &plans)
        .expect("compile");

    // 1. Embedded directive inside own-line comment is trailing (not standalone) so disable/next do not apply to following lines.
    let src_nested = b"# note # disable[r1]\n# note # next[r1]\nhit\n";
    let provider_nested = directive_provider(
        43,
        (39, 42),
        vec![
            RawComment {
                span: harness::span(0, 20),
                body: harness::span(1, 20),
            },
            RawComment {
                span: harness::span(21, 38),
                body: harness::span(22, 38),
            },
        ],
    );
    let mut exec_nested = harness::make_exec(&provider_nested);
    let hits_nested = exec_nested
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&src_nested[..]),
        )
        .expect("execute nested")
        .hits;
    let got_nested: Vec<(usize, u32, u32)> = hits_nested
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got_nested, vec![(0, 39, 42), (1, 28, 38)]);

    // 2. Opening-line bracket extends line directive + audit leader span includes `#` for nested comment.
    let src_bracket = b"x = ( # same[r1]\n  hit # same[r1]\n)\n";
    let provider_bracket = directive_provider(
        36,
        (19, 22),
        vec![
            RawComment {
                span: harness::span(6, 16),
                body: harness::span(7, 16),
            },
            RawComment {
                span: harness::span(23, 33),
                body: harness::span(24, 33),
            },
        ],
    );
    let mut exec_bracket = harness::make_exec(&provider_bracket);
    let hits_bracket = exec_bracket
        .execute(
            &prog,
            FileContext::from("a.py"),
            ByteSlice::from(&src_bracket[..]),
        )
        .expect("execute bracket")
        .hits;
    let got_bracket: Vec<(usize, u32, u32)> = hits_bracket
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got_bracket, vec![(1, 23, 33)]);
}

fn build_mixed_match_and_extract_programs() -> (DirectProgram, ExtractProgram) {
    let compiler = compiler::factory::new(QuietKit);
    let line_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from("BADLINE"))],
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
    let ast_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("bad")),
                }],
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
    let prog = compiler
        .compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[line_plan, ast_plan.clone()],
        )
        .expect("compile match program");
    let extract_direct = compiler
        .compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[ast_plan],
        )
        .expect("compile extract direct program");
    let extract_prog = ExtractProgram {
        direct: extract_direct,
        relations: Box::new([ExtractRelationHeader {
            name: Box::from("calls"),
            columns: Box::new([Box::from("name")]),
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
    (prog, extract_prog)
}

#[test]
fn execute_and_extract_runs_single_session_and_preserves_rejected_acceptance() {
    let (prog, extract_prog) = build_mixed_match_and_extract_programs();

    // 1. Accepted file: mixed match + extract executes in ONE single provider parse session.
    let accepted_src = b"bad()\nBADLINE\n";
    let accepted_provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 14, vec![1]),
            harness::make_leaf_node(2, 0, 0, 3, "bad"),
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
    let mut exec_acc = harness::make_exec(&accepted_provider);
    let mut profile = ExecutionProfile::from(&prog);
    let mut acc_rows = Vec::new();
    let outcome = exec_acc
        .execute_and_extract_profiled(
            &prog,
            DirectExtractPlan::Extract {
                program: &extract_prog,
                rows: &mut acc_rows,
            },
            FileContext::from("bad_ok.py"),
            ByteSlice::from(&accepted_src[..]),
            &mut profile,
        )
        .expect("accepted execute_and_extract succeeds");
    assert_eq!(accepted_provider.parses.get(), 1, "must parse only once");
    assert_eq!(outcome.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(outcome.hits.len(), 2);
    assert_eq!(acc_rows.len(), 1);

    // 2. Rejected file: preserves `SyntaxAcceptance::Rejected`, drops all AST hits & extracted rows.
    let rejected_src = b"broken (\nBADLINE\n";
    let rejected_provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 17, vec![1]),
            harness::make_leaf_node(2, 0, 0, 3, "bad"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Rejected,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut exec_rej = harness::make_exec(&rejected_provider);
    let mut rej_rows = Vec::new();
    let rej_outcome = exec_rej
        .execute_and_extract(
            &prog,
            DirectExtractPlan::Extract {
                program: &extract_prog,
                rows: &mut rej_rows,
            },
            FileContext::from("bad.py"),
            ByteSlice::from(&rejected_src[..]),
        )
        .expect("rejected execute_and_extract surfaces honest acceptance");
    assert_eq!(rejected_provider.parses.get(), 1, "must parse only once");
    assert_eq!(rej_outcome.acceptance, SyntaxAcceptance::Rejected);
    let rej_rules: Vec<usize> = rej_outcome.hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(
        rej_rules,
        vec![0],
        "R4.13: rejected file must retain syntax-independent line hit (rule 0) and drop AST hit (rule 1)"
    );
    assert_eq!(
        rej_rows,
        Vec::new(),
        "rejected file must emit zero extracted rows"
    );

    // 3. `extract_rows` on a rejected file returns `Err(WalkError::Rejected)` honestly.
    let mut err_rows = ExtractedRowList(Vec::new());
    assert_eq!(
        exec_rej.extract_rows(
            &extract_prog,
            FileContext::from("bad.py"),
            ByteSlice::from(&rejected_src[..]),
            &mut err_rows,
        ),
        Err(WalkError::Rejected)
    );
}
