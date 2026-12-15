//! Unit tests for typed query checking via `LowerServicePort::judge` (`domain/plan/tests.tsv` typing rows).

use crate::cases::{check_query, check_query_with, lower_service, sample_kinds};
use crate::lower::errors::PlanError;
use crate::lower::interface::LowerServicePort as _;
use ryo_ryoql::CheckError;

fn assert_refused(source: &str, expected_substring: &str) {
    let checked = check_query(source);
    let err = lower_service()
        .judge(&checked, &sample_kinds())
        .expect_err(&format!("expected refusal for query:\n{source}"));
    assert!(
        matches!(err, PlanError::Refused(CheckError::Located { .. })),
        "expected PlanError::Refused(CheckError::Located), got {err:?} for:\n{source}"
    );
    let rendered = err.to_string();
    assert!(
        rendered.contains(expected_substring),
        "expected `{expected_substring}` in `{rendered}` for:\n{source}"
    );
}

#[test]
fn type_mismatch_is_refused() {
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\" where kind = 1;\nemit n subject \"file\" key(\"span\");",
        "cannot compare these two sides",
    );
}

#[test]
fn judge_refusal_rows_cover_argument_and_typing_faults() {
    // Row 04: span-bounds extra argument.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\";\nlet b = span-bounds(from=n, span=\"span\", start-output=\"lo\", end-output=\"hi\", bogus=\"x\");\nemit b subject \"file\" key(\"span\");",
        "span-bounds has an extra or repeated argument `bogus`",
    );

    // Row 05/09: source-matches extra argument & missing named capture.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\";\nlet s = source-matches(from=n, span=\"span\", pattern=\"abc\", output=\"m\", extra=\"x\");\nemit s subject \"file\" key(\"span\");",
        "source-matches has an extra or repeated argument `extra`",
    );
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\";\nlet s = source-matches(from=n, span=\"span\", pattern=\"abc\", output=\"m\", capture=\"missing_cap\", capture-output=\"c\");\nemit s subject \"file\" key(\"span\");",
        "source-matches regex has no named capture `missing_cap`",
    );

    // Row 17: duplicate output column.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\";\nlet g = group-count(from=n, keys=[\"file\"], count=\"file\");\nemit g subject \"file\" key(\"file\");",
        "output column `file` already exists",
    );

    // Row 18: invalid literal regex refused by judge before any file is read.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\" where matches(text, \"[unclosed\");\nemit n subject \"file\" key(\"span\");",
        "invalid regular expression:",
    );

    // Row 21: unknown column in select and emit.
    assert_refused(
        "let n = select zzz, file, span from \"syntax-tree\";\nemit n subject \"file\" key(\"span\");",
        "no column named `zzz` here",
    );
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\";\nemit n subject \"file\" key(\"missing_key\");",
        "no column named `missing_key` here",
    );

    // Row 22: computed columns are typed and checking continues cleanly (not refused).
    let computed = check_query(
        "let n = select id, file, span, concat(kind, \"_x\") as tagged from \"syntax-tree\";\nlet m = select id, file, span, tagged from n where starts_with(tagged, \"alpha\");\nemit m subject \"file\" key(\"span\");",
    );
    let judged = lower_service()
        .judge(&computed, &sample_kinds())
        .expect("computed columns must continue typing cleanly");
    assert!(
        !judged.headings.is_empty(),
        "computed column query must emit headings"
    );

    // Row 23: negated condition nested in `or` (Any) is refused.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\" or not (kind = \"alpha-item\");\nemit n subject \"file\" key(\"span\");",
        "not a negated one",
    );

    // Row 24/25: unknown side and unknown side column.
    assert_refused(
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select id, file, span from \"syntax-tree\";\nlet j = select z.id, l.file, l.span from a as l join b as r on l.id = r.id;\nemit j subject \"file\" key(\"span\");",
        "no side of the join is named `z`",
    );
    assert_refused(
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select id, file, span from \"syntax-tree\";\nlet j = select r.nope, l.file, l.span from a as l join b as r on l.id = r.id;\nemit j subject \"file\" key(\"span\");",
        "the side `r` of the join has no column named `nope`",
    );

    // Row 28: order column not a number.
    assert_refused(
        "let n = select id, file, span, kind from \"syntax-tree\";\nlet g = group-min(from=n, keys=[\"file\"], order=\"kind\");\nemit g subject \"file\" key(\"span\");",
        "is not one",
    );

    // Row 29: written row width mismatch.
    assert_refused(
        "let r = rows(from=[[\"only_one\"]], columns=[\"a\", \"b\"]);\nemit r subject \"a\" key(\"b\");",
        "has 1 cells, and `columns` names 2",
    );

    // Row 30: string test on non-text column.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\" where matches(span, \"^a\");\nemit n subject \"file\" key(\"span\");",
        "is not text",
    );

    // Row 31: function arity error.
    assert_refused(
        "let n = select id, file, span from \"syntax-tree\" where kind = concat(\"only_one\");\nemit n subject \"file\" key(\"span\");",
        "`concat` takes at least two arguments",
    );

    // Row 32: unknown decoded word on enum/word column (`defines.kind`).
    assert_refused(
        "let d = select name, file, span from \"defines\" where kind = \"not_a_real_define_kind\";\nemit d subject \"file\" key(\"span\");",
        "not_a_real_define_kind",
    );

    // Row 33: bad argument (`union` with mismatched columns, `antijoin` mismatched key counts).
    assert_refused(
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select file, span from \"syntax-tree\";\nlet u = union(left=a, right=b);\nemit u subject \"file\" key(\"span\");",
        "expected the same columns as the left input",
    );
    assert_refused(
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select id, file, span from \"syntax-tree\";\nlet j = antijoin(left=a, right=b, left-on=[\"id\", \"file\"], right-on=[\"id\"]);\nemit j subject \"file\" key(\"span\");",
        "expected as many left keys as right keys",
    );
}

#[test]
fn judge_refuses_cross_file_source_matches() {
    // `source-dependency` is a project-scoped catalog relation: `source-matches` must refuse it.
    let checked = check_query(
        "let p = select source, target, span from \"source-dependency\";\nlet s = source-matches(from=p, span=\"span\", pattern=\"todo\", output=\"hit\");\nemit s subject \"source\" key(\"span\");",
    );
    let err = lower_service()
        .judge(&checked, &sample_kinds())
        .expect_err("project-scoped input must be refused for source-matches");
    assert!(matches!(
        err,
        PlanError::Refused(CheckError::Located { .. })
    ));
}

#[test]
fn judge_order_prioritizes_typed_refusals_before_unknown_kind() {
    let both = check_query(
        "let bad_kind = select id, file, span from \"syntax-tree\" where kind = \"gamma-unknown\";\nlet bad_type = select id, file, span from bad_kind where span = 1;\nemit bad_type subject \"file\" key(\"span\");",
    );
    let err = lower_service()
        .judge(&both, &sample_kinds())
        .expect_err("typed fault must be reported");
    assert!(
        matches!(err, PlanError::Refused(_)),
        "typed fault must precede UnknownKind, got {err:?}"
    );
}

#[test]
fn shared_step_typed_once_across_repeated_fragment_calls() {
    let frag = "\
input nodes: relation<id: node, file: file, span: span>;
output relation<id: node, file: file, span: span>;
let kept = select id, file, span from nodes;
return kept;";
    let root = "\
import keep from \"shared/keep\";
let base = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let a = keep(nodes=base);
let b = keep(nodes=base);
let u = union(left=a, right=b);
emit u subject \"file\" key(\"span\");";
    let checked = check_query_with(
        root,
        &[("shared/keep", frag)],
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let judged = lower_service()
        .judge(&checked, &sample_kinds())
        .expect("repeated fragment calls judge cleanly");
    assert!(u64::from(judged.steps) > 0);
    assert_eq!(judged.headings.len(), 3);
}

#[test]
fn union_matches_columns_by_name_regardless_of_order() {
    let query = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select span, id, file from \"syntax-tree\" where kind = \"alpha-item\";
let u = union(left=a, right=b);
emit u subject \"file\" key(\"span\");";
    let judged = lower_service()
        .judge(&check_query(query), &sample_kinds())
        .expect("union with reordered columns of matching names and kinds must judge cleanly");
    let headings: Vec<&str> = judged.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(headings, vec!["id", "file", "span"]);
}

#[test]
fn group_digest_is_number_and_ordered_dfs_omits_order_heading() {
    let digest_q = "\
let n = select id, file, span, kind from \"syntax-tree\";
let d = group-digest(from=n, keys=[\"file\"], distinct=\"kind\", digest=\"sig\", count=\"cnt\");
let kept = select file, sig, cnt from d where sig = 3;
emit kept subject \"file\" key(\"file\");";
    let judged_digest = lower_service()
        .judge(&check_query(digest_q), &sample_kinds())
        .expect("group-digest digest column must be typed as Number");
    let digest_headings: Vec<&str> = judged_digest.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(digest_headings, vec!["file", "sig", "cnt"]);
    assert_refused(
        "let n = select id, file, span, kind from \"syntax-tree\";\nlet d = group-digest(from=n, keys=[\"file\"], distinct=\"kind\", digest=\"sig\", count=\"cnt\");\nlet bad = select file, sig from d where sig = \"text\";\nemit bad subject \"file\" key(\"file\");",
        "cannot compare these two sides",
    );

    let dfs_q = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let nodes = select id, file from \"syntax-tree\";
let raw_edges = select parent, child, ordinal from \"syntax-child\";
let edges = select l.file, r.parent, r.child, r.ordinal from nodes as l join raw_edges as r on l.id = r.parent;
let walk = ordered-dfs(from=roots, edges=edges, keys=[\"file\"], root=\"id\", source=\"parent\", destination=\"child\", order=\"ordinal\", edge=\"child\", output=\"pos\");
emit walk subject \"file\" key(\"pos\");";
    let judged_dfs = lower_service()
        .judge(&check_query(dfs_q), &sample_kinds())
        .expect("ordered-dfs must judge cleanly");
    let dfs_headings: Vec<&str> = judged_dfs.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(
        dfs_headings,
        vec!["file", "id", "parent", "child", "child", "pos"]
    );
}

#[test]
fn typing_service_accepts_a_query_with_select_and_call() {
    use instrumentation::Off;
    use ryo_relations::{CatalogService, DescriptionService, TermsService};
    let service = crate::factory::new((
        CatalogService,
        DescriptionService,
        TermsService,
        crate::factory::new(Off).sessions(),
    ))
    .typing();
    let checked = check_query(
        "let n = select id, file, span from \"syntax-tree\";\nlet kept = project(from=n, columns=[\"span\",\"file\"]);\nemit kept subject file key(span);",
    );
    check_projection(&service, &checked);
}

fn check_projection(service: &impl super::interface::TypingServicePort, checked: &CheckedQuery) {
    use crate::typing::types::TypedQuery;
    use ryo_operators::StepCount;
    assert_eq!(
        service.check(checked),
        Ok(TypedQuery {
            steps: StepCount::from(2_u64),
            headings: ["span", "file"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec(),
        })
    );
    assert_eq!(
        service.check(&check_query(crate::cases::ALPHA_ROOT_QUERY)),
        Ok(TypedQuery {
            steps: StepCount::from(1_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec(),
        })
    );
}

use crate::typing::types::{NativeEdges, TypedStep, TypingState};
use ryo_operators::StepScope;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::{Call, CheckedQuery, Expression, StepName};
use ryo_table::table::types::{CellKind, ColumnName};

impl PartialEq for TypedStep {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.scope == other.scope
            && self.native_edges == other.native_edges
            && self.fields.len() == other.fields.len()
            && self.fields.iter().zip(&other.fields).all(|(lhs, rhs)| {
                lhs.name == rhs.name && lhs.kind == rhs.kind && lhs.words == rhs.words
            })
    }
}

/// A local step with an explicit ordered schema and unrestricted vocabulary.
pub(super) fn local_step(name: &StepName, columns: &[(&str, CellKind)]) -> TypedStep {
    TypedStep {
        name: Some(name.clone()),
        scope: StepScope::PerFile,
        native_edges: NativeEdges::Other,
        fields: columns
            .iter()
            .map(|&(column, kind)| ColumnDescription {
                name: ColumnName::from(column.to_owned()),
                kind,
                words: Vocabulary::Open,
            })
            .collect(),
    }
}

/// Parse a real operator in a program with one named input.
pub(super) fn operator_query(expression: &str) -> CheckedQuery {
    check_query(&format!(
        r#"let n = select * from "syntax-tree";
let result = {expression};
emit result subject file key(span);"#
    ))
}

/// Bind only the declared input schema. The checker determines the result independently.
pub(super) fn operator_input<'q>(
    query: &'q CheckedQuery,
    columns: &[(&str, CellKind)],
) -> (TypingState<'q>, &'q StepName, &'q Call) {
    let mut state = crate::cases::typing_state(query);
    let input = &query.linked.steps[0];
    let result = &query.linked.steps[1];
    let Expression::Call(call) = &result.expression else {
        panic!("expected operator")
    };
    state.steps.push(local_step(&input.name, columns));
    (state, &result.name, call)
}

/// The operator cannot read the named step before it is typed.
pub(super) fn missing_input(state: &TypingState<'_>) -> crate::typing::errors::TypingError {
    crate::typing::errors::TypingError::UnknownStep {
        name: crate::lower::types::WrittenText::from("n".to_owned()),
        span: state.span,
    }
}

#[test]
fn statement_typing_contract() {
    use instrumentation::Off;
    check(&super::factory::new(
        crate::factory::select(&Off),
        crate::factory::calls(&Off),
        super::concepts::checks::factory::new(&Off),
    ));
}

fn check(service: &impl crate::typing_sessions::interface::StatementTypingServicePort) {
    use crate::typing::types::{PreparedTyping, TypingRefusal};
    use crate::{
        lower::types::WrittenText,
        typing::errors::TypingError,
        typing::types::{LocatedFault, TypedQuery},
    };
    use ryo_operators::StepCount;
    let query = check_query(crate::cases::ALPHA_ROOT_QUERY);
    let state = crate::cases::typing_state(&query);
    let prepared = PreparedTyping {
        query: &query,
        catalog_steps: state.catalog_steps,
        closed_words: state.closed_words,
        hosted: state.steps,
    };
    assert_eq!(
        service.run_typing(prepared),
        Ok(TypedQuery {
            steps: StepCount::from(1_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    let mut invalid = query.clone();
    invalid.linked.emit.subject = ColumnName::from("absent".to_owned());
    let invalid_state = crate::cases::typing_state(&invalid);
    let invalid_prepared = PreparedTyping {
        query: &invalid,
        catalog_steps: invalid_state.catalog_steps,
        closed_words: invalid_state.closed_words,
        hosted: invalid_state.steps,
    };
    assert_eq!(
        service.run_typing(invalid_prepared),
        Err(TypingRefusal {
            steps: StepCount::from(1_u64),
            fault: Box::new(LocatedFault {
                origin: invalid.linked.emit_origin.clone(),
                error: TypingError::UnknownColumn {
                    name: WrittenText::from("absent".to_owned()),
                    span: invalid.linked.emit.span
                }
            })
        })
    );
}
