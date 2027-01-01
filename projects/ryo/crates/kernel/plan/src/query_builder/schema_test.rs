//! Unit proofs for `query_builder::schema` boundary conversions.

use super::schema::{AutoAnchor, FileAnchor, LineAnchor, Shape};
use super::schema::{ColumnName, QueryRelationName};
use super::types::{
    AstFieldName, CaptureName, DirectiveArg, GlobPattern, IntLiteral, KindName, LineNumber,
    LiteralText, OperatorName, RegexPattern, RepeatCount,
};
use super::types::{LexicalTest, NodeTest};

#[test]
fn converts_text_and_numeric_newtypes_round_trip() {
    let kind = KindName::from(String::from("ident"));
    assert_eq!(KindName::from(&kind).as_ref(), "ident");
    assert_eq!(KindName::from(Box::<str>::from("ident")), kind);

    let field = AstFieldName::from("left");
    assert_eq!(AstFieldName::from(&field).as_ref(), "left");
    assert_eq!(AstFieldName::from(String::from("left")), field);
    assert_eq!(AstFieldName::from(Box::<str>::from("left")), field);

    let op = OperatorName::from("==");
    assert_eq!(OperatorName::from(&op).as_ref(), "==");
    assert_eq!(OperatorName::from(String::from("==")), op);
    assert_eq!(OperatorName::from(Box::<str>::from("==")), op);

    let lit = LiteralText::from("abc");
    assert_eq!(LiteralText::from(&lit).as_ref(), "abc");
    assert_eq!(LiteralText::from(String::from("abc")), lit);
    assert_eq!(LiteralText::from(Box::<str>::from("abc")), lit);

    let re = RegexPattern::from("^a+$");
    assert_eq!(RegexPattern::from(&re).as_ref(), "^a+$");
    assert_eq!(RegexPattern::from(String::from("^a+$")), re);
    assert_eq!(RegexPattern::from(Box::<str>::from("^a+$")), re);

    let glob = GlobPattern::from("src/**");
    assert_eq!(GlobPattern::from(&glob).as_ref(), "src/**");
    assert_eq!(GlobPattern::from(String::from("src/**")), glob);
    assert_eq!(GlobPattern::from(Box::<str>::from("src/**")), glob);

    let cap = CaptureName::from("x");
    assert_eq!(CaptureName::from(&cap).as_ref(), "x");
    assert_eq!(CaptureName::from(String::from("x")), cap);
    assert_eq!(CaptureName::from(Box::<str>::from("x")), cap);

    let rel = QueryRelationName::from("defs");
    assert_eq!(QueryRelationName::from(&rel).as_ref(), "defs");
    assert_eq!(QueryRelationName::from(String::from("defs")), rel);
    assert_eq!(QueryRelationName::from(Box::<str>::from("defs")), rel);

    let col = ColumnName::from("name");
    assert_eq!(ColumnName::from(&col).as_ref(), "name");
    assert_eq!(ColumnName::from(String::from("name")), col);
    assert_eq!(ColumnName::from(Box::<str>::from("name")), col);

    let arg = DirectiveArg::from("allow");
    assert_eq!(DirectiveArg::from(&arg).as_ref(), "allow");
    assert_eq!(DirectiveArg::from(String::from("allow")), arg);
    assert_eq!(DirectiveArg::from(Box::<str>::from("allow")), arg);

    assert_eq!(usize::from(LineNumber::from(7_usize)), 7_usize);
    assert_eq!(usize::from(RepeatCount::from(3_usize)), 3_usize);
    assert_eq!(i64::from(IntLiteral::from(-9_i64)), -9_i64);
}

#[test]
fn converts_all_anchor_kinds_into_shape() {
    assert!(matches!(
        Shape::from(AutoAnchor::kind("ident")),
        Shape::Auto(_)
    ));
    assert!(matches!(
        NodeTest::from(LexicalTest::Matches("^abc$".into())),
        NodeTest::Matches(_)
    ));
    assert!(matches!(Shape::from(LineAnchor::any()), Shape::Line(_)));
    assert!(matches!(Shape::from(FileAnchor::whole()), Shape::File(_)));
}
