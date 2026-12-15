//! Unit tests for pass expression and column-mention walks.
use crate::passes::concepts::expressions::service as expressions;
use crate::passes::concepts::expressions::service::{
    aliases_read, conjuncts, constant_alias, read_alias,
};
use crate::passes::concepts::expressions::types::{Mention, ReadAlias};
use ryo_operators::{
    AliasName, ExpressionColumn, ExpressionPair, LiteralText, PlanConstant, PlanExpression,
    SourceAlias,
};
use ryo_table::table::types::ColumnName;

#[test]
fn expression_walks_collect_aliases_and_conjuncts() {
    let col_a = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(AliasName::from(String::from("l"))),
        column: ColumnName::from(String::from("id")),
    });
    let col_b = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(AliasName::from(String::from("r"))),
        column: ColumnName::from(String::from("parent")),
    });
    let both = PlanExpression::And(ExpressionPair {
        left: Box::new(col_a),
        right: Box::new(col_b),
    });
    assert_eq!(conjuncts(&both).len(), 2);
    assert_eq!(aliases_read(&both).len(), 2);
    assert_eq!(read_alias(&SourceAlias::Unwritten), ReadAlias::Unaliased);
    assert_eq!(
        constant_alias(&PlanConstant::Text(LiteralText::from(String::from("l")))),
        ReadAlias::Named(AliasName::from(String::from("l")))
    );
    let found = expressions::any_column(&both, &|_, name| {
        if matches!(name, PlanConstant::Text(text) if text.as_ref() == "parent") {
            Mention::Found
        } else {
            Mention::Absent
        }
    });
    assert_eq!(found, Mention::Found);
}
