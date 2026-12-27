//! R2.21 linear-time scaling proof for comment-directive auditing with long code lists.

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{FileContext, ScreenMode};
use super::super::harness::{
    DirectTestError, FixtureProvider, QuietKit, make_exec, make_node, span, test_caps,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{KindBits, Offset, SyntaxAcceptance};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, StructuralMatch,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;
use std::fmt::Write as _;
use std::time::Instant;

fn build_wide_noqa_plans() -> [MatchPlan; 2] {
    let directive = WordText::from(r"^\s*(?P<same>noqa)(?::\s*(?P<list>.*?))?\s*$");
    let entry = WordText::from("(?P<name>[A-Z][A-Z0-9]+)");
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
                rules: Box::new([WordText::from("C199")]),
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
                rules: Box::new([WordText::from("RUF100")]),
            },
        },
        alternatives: Vec::new(),
    };
    [rule_plan, audit_plan]
}

#[test]
fn r2_21_2000_hits_on_200_code_noqa_lists_run_in_linear_time() -> Result<(), DirectTestError> {
    // R2.21: 2,000 findings on lines each carrying a 200-code `# noqa: C000, C001, ..., C199` list
    // with active `AuditComments` (`RUF100`) must mark matched codes in O(1) via `AuditDirectiveIndex`
    // rather than scanning the 200-code list on every hit.
    const LINES: usize = 10;
    const HITS_PER_LINE: usize = 200;

    let compiler = compiler::factory::new(QuietKit);
    let plans = build_wide_noqa_plans();
    let prog = compiler.compile_with_capabilities(&[], test_caps(), &plans)?;

    // Build 10 lines, each with 200 findings and a 200-code `# noqa: C000, ..., C199` comment
    // -> 2,000 hits total, every hit matching the LAST code (`C199`) in a 200-code list.
    let mut code_list = String::new();
    for code_idx in 0..200_usize {
        if code_idx > 0 {
            code_list.push_str(", ");
        }
        assert!(
            write!(code_list, "C{code_idx:03}").is_ok(),
            "in-memory String write failed"
        );
    }
    let mut src = Vec::new();
    let mut nodes = vec![make_node(1, 0, 0, 0, Vec::new())];
    let mut comments = Vec::new();
    let mut root_children = Vec::new();
    for _ in 0..LINES {
        for _ in 0..HITS_PER_LINE {
            let start = u32::try_from(src.len()).unwrap_or(0);
            src.extend_from_slice(b"x;");
            let end = u32::try_from(src.len()).unwrap_or(0);
            let id = nodes.len();
            root_children.push(id);
            nodes.push(make_node(2, 0, start, end, Vec::new()));
        }
        let comment_start = u32::try_from(src.len()).unwrap_or(0);
        src.extend_from_slice(b"# noqa: ");
        src.extend_from_slice(code_list.as_bytes());
        let comment_end = u32::try_from(src.len()).unwrap_or(0);
        src.push(b'\n');
        comments.push(RawComment {
            span: span(comment_start, comment_end),
            body: span(comment_start + 1, comment_end),
        });
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0);
    nodes[0].facts.span.end = Offset(total_end);
    nodes[0].children = root_children;

    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments,
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let started = Instant::now();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("wide_noqa.py"),
            ByteSlice::from(&*src),
            ScreenMode::Screened,
        )?
        .hits;
    let elapsed = started.elapsed();

    let c199_hits = hits.iter().filter(|hit| hit.rule.0 == 0).count();
    let audit_hits = hits.iter().filter(|hit| hit.rule.0 == 1).count();
    assert_eq!(
        c199_hits, 0,
        "all 2,000 C199 findings must be suppressed by their line's # noqa list"
    );
    assert_eq!(
        audit_hits, LINES,
        "each of the 10 lines has 199 unused codes (C000..C198) so RUF100 emits 10 audit spans"
    );
    assert!(
        elapsed.as_millis() < 150,
        "R2.21: 2,000 hits on 200-code noqa lists took {}ms (must run linearly)",
        elapsed.as_millis()
    );
    Ok(())
}
