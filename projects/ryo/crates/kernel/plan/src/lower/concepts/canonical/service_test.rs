//! Unit tests for predicate canonicalization and alpha-equivalence.
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::lower::concepts::canonical::interface::CanonicalServicePort;
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use crate::lower::concepts::canonical::interface::ScanConditionServicePort;
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use crate::lower::types::ProjectedColumns;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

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
    let owner = super::factory::new(Off);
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
        owner.canonicalize_expr(&or_form),
        owner.canonicalize_expr(&in_form),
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
    let canon_neq = owner.canonicalize_expr(&neq_and);
    assert!(
        matches!(canon_neq, PlanExpression::And(_)),
        "!= and != must remain an And expression to preserve NULL rejection"
    );
    assert_ne!(canon_neq, owner.canonicalize_expr(&not_in));
}

#[test]
fn alpha_equivalence_merges_distinct_source_aliases_but_not_mismatched_unknown_alias() {
    let owner = super::factory::new(Off);
    let key = |src_alias: SourceAlias, col_alias: SourceAlias| {
        let mut select = SelectArguments {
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
        };
        owner.normalize_key(&mut select);
        select
    };

    let alias_a = SourceAlias::Written(AliasName::from("a".to_owned()));
    let alias_n = SourceAlias::Written(AliasName::from("n".to_owned()));
    let alias_bogus = SourceAlias::Written(AliasName::from("bogus".to_owned()));

    let call_a = key(alias_a.clone(), alias_a.clone());
    let call_n = key(alias_n.clone(), alias_n);
    let call_unwritten = key(SourceAlias::Unwritten, SourceAlias::Unwritten);

    assert_eq!(call_a, call_n);
    assert_eq!(call_a, call_unwritten);

    let fallback_valid = key(SourceAlias::Unwritten, alias_bogus.clone());
    let mismatch_fault = key(alias_a, alias_bogus);
    assert_ne!(
        fallback_valid, mismatch_fault,
        "single-source unwritten fallback must not merge with mismatched written alias"
    );
}

#[test]
fn single_source_canonicalization_preserves_unwritten_literal_fallback() {
    let source_shape = Shape::from(vec![
        ryo_table::table::types::ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: ryo_table::table::types::CellKind::File,
        },
        ryo_table::table::types::ShapeColumn {
            name: ColumnName::from("target".to_owned()),
            kind: ryo_table::table::types::CellKind::Symbol,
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
    let owner = super::factory::new(log.clone());
    let point = crate::cases::NORMALIZE_SELECT;
    assert_eq!(count_enters(&log.events(), point), 0);
    owner.normalize_select(&mut select, std::slice::from_ref(&source_shape));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);

    let canon_zero = SourceAlias::Written(AliasName::from("$0".to_owned()));
    assert_eq!(select.sources[0].alias, canon_zero);
    let SelectedColumns::Items(shared) = &select.columns else {
        panic!("expected listed columns");
    };
    let items = shared.as_ref();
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
        *cond.as_ref(),
        eq_text(canon_zero.clone(), "target", "foo"),
        "real condition columns normalize to $0"
    );

    // Without a shape for step zero the service must use PreserveAll.
    owner.normalize_select(&mut preserve_copy, &[]);
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
    assert_eq!(
        preserve_copy.condition,
        RowCondition::Tested(eq_text(SourceAlias::Unwritten, "target", "foo").into())
    );
    assert_eq!(preserve_copy.sources[0].alias, canon_zero);
    let SelectedColumns::Items(preserved_shared) = &preserve_copy.columns else {
        panic!("expected listed columns");
    };
    let preserved_items = preserved_shared.as_ref();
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

#[test]
fn canonical_contract() {
    check(&super::factory::new(Off));
}

fn check(
    service: &(
         impl SelectNormalizationServicePort
         + CanonicalServicePort
         + ProjectionColumnsServicePort
         + ScanConditionServicePort
     ),
) {
    let alias = SourceAlias::Written(AliasName::from("s".to_owned()));
    let zero = SourceAlias::Written(AliasName::from("$0".to_owned()));
    let step = StepNumber::from(0_usize);
    let kind = ColumnName::from("kind".to_owned());
    let shape = Shape::from(vec![ryo_table::table::types::ShapeColumn {
        name: kind.clone(),
        kind: ryo_table::table::types::CellKind::Symbol,
    }]);
    let select = |source: SourceAlias, column: SourceAlias| SelectArguments {
        sources: vec![SelectSource {
            step,
            alias: source,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(eq_text(column, "kind", "root").into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let mut original = select(alias.clone(), SourceAlias::Unwritten);
    let expected = select(zero.clone(), zero.clone());
    let mut key = original.clone();
    assert_ne!(original, expected);
    service.normalize_select(&mut original, std::slice::from_ref(&shape));
    assert_eq!(original, expected);
    assert_ne!(key, expected);
    service.normalize_key(&mut key);
    assert_eq!(key, expected);
    assert_eq!(service.has_canonical_aliases(&original), Presence::Present);
    let predicate = eq_text(alias.clone(), "kind", "root");
    let repeated = PlanExpression::And(ExpressionPair {
        left: Box::new(predicate.clone()),
        right: Box::new(predicate.clone()),
    });
    assert_eq!(service.canonicalize_expr(&repeated), predicate);
    let named = select(alias.clone(), alias.clone());
    let mut projection = FxHashMap::default();
    let _previous = projection.insert(kind.clone(), ColumnName::from("category".to_owned()));
    let projection = ProjectedColumns(projection);
    assert_eq!(
        projection.0.iter().collect::<Vec<_>>(),
        [(&kind, &ColumnName::from("category".to_owned()))]
    );
    assert_eq!(
        service.projected_columns(&named, &projection),
        Presence::Present
    );
    assert_eq!(
        service.rewrite_expr_columns(&predicate, &projection),
        eq_text(alias.clone(), "category", "root")
    );
    assert_eq!(service.scan_alias(), zero);
    assert_eq!(
        service.references_projected_columns(&named, step, &[kind]),
        Presence::Present
    );
    assert_eq!(
        service.references_projected_columns(&named, step, &[]),
        Presence::Absent
    );
    assert_eq!(
        service.resolves_condition(&predicate, &alias, shape.as_ref()),
        Presence::Present
    );
    assert_eq!(
        service.resolves_condition(&predicate, &zero, shape.as_ref()),
        Presence::Absent
    );
    assert_eq!(
        service.scan_condition(&named, &repeated, &alias, &zero),
        eq_text(zero.clone(), "kind", "root")
    );
}

#[test]
fn helper_projection_requires_one_matching_source_in_every_reference() {
    let service = super::factory::new(Off);
    let alias = SourceAlias::Written(AliasName::from("helper".to_owned()));
    let second = SourceAlias::Written(AliasName::from("other".to_owned()));
    let mut columns = FxHashMap::default();
    let _previous = columns.insert(
        ColumnName::from("kind".to_owned()),
        ColumnName::from("category".to_owned()),
    );
    let columns = ProjectedColumns(columns);
    let predicate = eq_text(SourceAlias::Unwritten, "kind", "root");
    let mut select = SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: alias.clone(),
        }],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: ColumnName::from("name".to_owned()),
                value: col_expr(alias, "kind"),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(predicate.clone().into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    assert_eq!(
        service.projected_columns(&select, &columns),
        Presence::Present
    );
    assert_eq!(
        service.rewrite_expr_columns(&predicate, &columns),
        eq_text(SourceAlias::Unwritten, "category", "root")
    );
    select.condition = RowCondition::Tested(eq_text(second.clone(), "kind", "root").into());
    assert_eq!(
        service.projected_columns(&select, &columns),
        Presence::Absent
    );
    select.condition =
        RowCondition::Tested(eq_text(SourceAlias::Unwritten, "missing", "root").into());
    assert_eq!(
        service.projected_columns(&select, &columns),
        Presence::Absent
    );
    select.condition = RowCondition::Tested(predicate.into());
    assert_eq!(
        service.projected_columns(&select, &columns),
        Presence::Present
    );
    select.sources.push(SelectSource {
        step: StepNumber::from(1_usize),
        alias: second,
    });
    assert_eq!(
        service.projected_columns(&select, &columns),
        Presence::Absent
    );
}

#[test]
fn membership_lists_compare_by_first_difference_then_length() {
    let service = super::factory::new(Off);
    let has = |values: &[&str]| {
        PlanExpression::In(ExpressionPair {
            left: Box::new(col_expr(SourceAlias::Unwritten, "kind")),
            right: Box::new(PlanExpression::List(
                values.iter().map(|value| text_lit(value)).collect(),
            )),
        })
    };
    let both = |left, right| {
        PlanExpression::And(ExpressionPair {
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let input = both(has(&["z"]), both(has(&["b", "a", "a"]), has(&["a"])));
    let expected = both(both(has(&["a"]), has(&["a", "b"])), has(&["z"]));
    assert_eq!(service.canonicalize_expr(&input), expected);
}

#[test]
fn pure_conjunction_orders_expression_variants_and_literal_kinds() {
    let service = super::factory::new(Off);
    let both = |left, right| {
        PlanExpression::And(ExpressionPair {
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let column = col_expr(SourceAlias::Unwritten, "id");
    let integer = PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(
        WholeNumber::from(3_i64),
    )));
    let text = text_lit("alpha");
    let input = both(text.clone(), both(integer.clone(), column.clone()));
    assert_eq!(
        service.canonicalize_expr(&input),
        both(both(column, integer), text)
    );
}
