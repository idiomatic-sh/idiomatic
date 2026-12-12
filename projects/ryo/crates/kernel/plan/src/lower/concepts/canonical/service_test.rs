//! Unit tests for predicate canonicalization and alpha-equivalence.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::lower::concepts::bases::types::OwnedInput;
use crate::lower::concepts::canonical::service::{
    SelectNormalization, canonicalize_expr, canonicalize_select_in_place,
};
use crate::lower::concepts::canonical::types::UnwrittenMode;
use crate::lower::concepts::merge::service::{
    canonicalize_call_for_key, finish_logical_builder, intern_merged_node, new_logical_builder,
};
use ryo_operators::{
    AliasName, Comparator, CountMark, ExpressionColumn, ExpressionPair, LiteralText, OperatorCall,
    PlanConstant, PlanExpression, PlanNodeId, ProbeMark, RowComparison, RowCondition,
    SelectArguments, SelectItem, SelectSource, SelectedColumns, SourceAlias, StepNumber, StepScope,
};
use ryo_table::ColumnName;

fn col_expr(alias: SourceAlias, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        column: ColumnName::from(name.to_owned()),
        alias,
    })
}

fn text_lit(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(LiteralText::from(text.to_owned())))
}

fn eq_text(alias: SourceAlias, col: &str, val: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(col_expr(alias, col)),
        right: Box::new(text_lit(val)),
    })
}

fn neq_text(alias: SourceAlias, col: &str, val: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::NotEqual,
        left: Box::new(col_expr(alias, col)),
        right: Box::new(text_lit(val)),
    })
}

#[test]
fn predicate_canonicalization_merges_or_into_in_and_preserves_not_equal_null_semantics() {
    let or_form = PlanExpression::Or(ExpressionPair {
        left: Box::new(eq_text(SourceAlias::Unwritten, "kind", "alpha-item")),
        right: Box::new(eq_text(SourceAlias::Unwritten, "kind", "alpha-root")),
    });
    let in_form = PlanExpression::In(ExpressionPair {
        left: Box::new(col_expr(SourceAlias::Unwritten, "kind")),
        right: Box::new(PlanExpression::List(vec![
            text_lit("alpha-root"),
            text_lit("alpha-item"),
            text_lit("alpha-root"),
        ])),
    });
    assert_eq!(
        canonicalize_expr(&or_form),
        canonicalize_expr(&in_form),
        "kind = a or kind = b must canonicalize identically to kind in [b, a, b]"
    );

    // `!= and !=` rejects NULL while `not in` admits NULL — MUST NOT rewrite `!= and !=` to `NotIn`!
    let neq_and = PlanExpression::And(ExpressionPair {
        left: Box::new(neq_text(SourceAlias::Unwritten, "kind", "alpha-root")),
        right: Box::new(neq_text(SourceAlias::Unwritten, "kind", "alpha-item")),
    });
    let not_in = PlanExpression::NotIn(ExpressionPair {
        left: Box::new(col_expr(SourceAlias::Unwritten, "kind")),
        right: Box::new(PlanExpression::List(vec![
            text_lit("alpha-item"),
            text_lit("alpha-root"),
        ])),
    });
    let canon_neq = canonicalize_expr(&neq_and);
    assert!(
        matches!(canon_neq, PlanExpression::And(_)),
        "!= and != must remain an And expression to preserve NULL rejection"
    );
    assert_ne!(canon_neq, canonicalize_expr(&not_in));
}

#[test]
fn alpha_equivalence_merges_distinct_source_aliases_but_not_mismatched_unknown_alias() {
    let make_select = |src_alias: SourceAlias, col_alias: SourceAlias| {
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: StepNumber::from(0_usize),
                alias: src_alias,
            }],
            columns: SelectedColumns::Items(
                vec![SelectItem {
                    name: ColumnName::from("id".to_owned()),
                    value: col_expr(col_alias.clone(), "id"),
                }]
                .into(),
            ),
            condition: RowCondition::Tested(eq_text(col_alias, "kind", "alpha-root").into()),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        })
    };

    let alias_a = SourceAlias::Written(AliasName::from("a".to_owned()));
    let alias_n = SourceAlias::Written(AliasName::from("n".to_owned()));
    let alias_bogus = SourceAlias::Written(AliasName::from("bogus".to_owned()));

    let call_a = make_select(alias_a.clone(), alias_a.clone());
    let call_n = make_select(alias_n.clone(), alias_n);
    let call_unwritten = make_select(SourceAlias::Unwritten, SourceAlias::Unwritten);

    let mut builder = new_logical_builder();
    let base_inputs = || vec![OwnedInput::Node(PlanNodeId::from(0_u32))];
    let id_a = intern_merged_node(&mut builder, &call_a, base_inputs(), StepScope::PerFile);
    let id_n = intern_merged_node(&mut builder, &call_n, base_inputs(), StepScope::PerFile);
    let id_u = intern_merged_node(
        &mut builder,
        &call_unwritten,
        base_inputs(),
        StepScope::PerFile,
    );
    assert_eq!(id_a, id_n);
    assert_eq!(id_a, id_u);

    let fallback_valid = make_select(SourceAlias::Unwritten, alias_bogus.clone());
    let mismatch_fault = make_select(alias_a, alias_bogus);
    assert_ne!(
        canonicalize_call_for_key(&fallback_valid),
        canonicalize_call_for_key(&mismatch_fault),
        "single-source unwritten fallback must not merge with mismatched written alias"
    );

    let prepared = finish_logical_builder(builder);
    assert_eq!(prepared.nodes.len(), 1);
}

#[test]
fn single_source_canonicalization_preserves_unwritten_literal_fallback() {
    let source_shape = ryo_table::Shape::from(vec![
        ryo_table::ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: ryo_table::CellKind::File,
        },
        ryo_table::ShapeColumn {
            name: ColumnName::from("target".to_owned()),
            kind: ryo_table::CellKind::Symbol,
        },
    ]);
    let mut select = SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: ColumnName::from("file".to_owned()),
                    value: col_expr(SourceAlias::Unwritten, "file"),
                },
                SelectItem {
                    name: ColumnName::from("binding".to_owned()),
                    value: col_expr(SourceAlias::Unwritten, "off"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(eq_text(SourceAlias::Unwritten, "target", "foo").into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };

    let mut preserve_copy = select.clone();
    let log = TestEventLog::default();
    let owner = SelectNormalization::new(log.clone());
    let point = "ryo_plan::lower::concepts::canonical::service::normalize_select";
    assert_eq!(count_enters(&log.events(), point), 0);
    owner.normalize_select(&mut select, std::slice::from_ref(&source_shape));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);

    let canon_zero = SourceAlias::Written(AliasName::from("$0".to_owned()));
    assert_eq!(select.sources[0].alias, canon_zero);
    let SelectedColumns::Items(shared) = &select.columns else {
        panic!("expected listed columns");
    };
    let items = ryo_operators::operator_catalog::service::items(shared);
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].value,
        col_expr(canon_zero.clone(), "file"),
        "real source columns normalize to $0 for cross-rule CSE"
    );
    assert_eq!(
        items[1].value,
        col_expr(SourceAlias::Unwritten, "off"),
        "missing unqualified names stay Unwritten so operator binding preserves text-literal fallback"
    );
    let RowCondition::Tested(cond) = &select.condition else {
        panic!("expected tested condition");
    };
    assert_eq!(
        *ryo_operators::compare::service::expression(cond),
        eq_text(canon_zero.clone(), "target", "foo"),
        "real condition columns normalize to $0"
    );

    canonicalize_select_in_place(&mut preserve_copy, UnwrittenMode::PreserveAll);
    assert_eq!(preserve_copy.sources[0].alias, canon_zero);
    let SelectedColumns::Items(preserved_shared) = &preserve_copy.columns else {
        panic!("expected listed columns");
    };
    let preserved_items = ryo_operators::operator_catalog::service::items(preserved_shared);
    assert_eq!(preserved_items.len(), 2);
    assert_eq!(
        preserved_items[0].value,
        col_expr(SourceAlias::Unwritten, "file"),
        "PreserveAll fails closed without a source shape"
    );
    assert_eq!(
        preserved_items[1].value,
        col_expr(SourceAlias::Unwritten, "off"),
    );
}
