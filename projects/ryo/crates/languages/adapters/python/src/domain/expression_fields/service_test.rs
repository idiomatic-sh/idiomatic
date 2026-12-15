//! The `expression_fields` service's cases: the fields the children of an expression fill, as its typed node says them, in the
//! order they are written.

use super::interface::ExpressionFieldsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::labels::types::Field;
use crate::domain::node::types::ChildField;
use ruff_python_ast::{AnyNodeRef, Stmt};

/// A source whose first statement is an expression asked for the fields of its children.
type Input = &'static str;
/// The names of the fields, in order, joined by a space.
type Value = &'static str;
/// A source the parser refuses, or with no statement.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_attribute_places_its_receiver_before_its_name"),
        word: Word::Succeeds,
        input: || "os.sep\n",
        expect: Expect::Value("value attr"),
    },
    Case {
        name: CaseName("a_conditional_expression_s_children_fill_body_test_and_orelse"),
        word: Word::Succeeds,
        input: || "yes if asked else no\n",
        expect: Expect::Value("body test orelse"),
    },
    Case {
        name: CaseName("a_comparison_s_first_operand_fills_left_and_the_rest_comparators"),
        word: Word::Succeeds,
        input: || "low < middle < high\n",
        expect: Expect::Value("left comparators comparators"),
    },
];

fn subject(source: Input) -> Result<Value, Failure> {
    let parsed = ruff_python_parser::parse_module(source).map_err(|_refused| ())?;
    let Some(Stmt::Expr(statement)) = parsed.syntax().body.first() else {
        return Err(());
    };
    let mut fields = Vec::new();
    super::factory::new(crate::fixtures::contract::QuietKit)
        .expression_child_fields(AnyNodeRef::from(statement.value.as_ref()), &mut fields);
    let names: Vec<&'static str> = fields.iter().map(|each| each.field.into()).collect();
    Ok(Box::leak(names.join(" ").into_boxed_str()))
}

/// Check each projection with the actual child and the expected label.
fn check(service: &impl ExpressionFieldsServicePort) {
    let parsed = ruff_python_parser::parse_module("a.b").expect("attribute expression");
    let Some(Stmt::Expr(statement)) = parsed.syntax().body.first() else {
        panic!("expected an expression")
    };
    let expression = statement.value.as_ref();
    let ruff_python_ast::Expr::Attribute(attr) = expression else {
        panic!("expected an attribute")
    };
    let value = attr.value.as_ref();
    let wanted = vec![ChildField {
        child: AnyNodeRef::from(value),
        field: Field::Value,
    }];
    let mut single = Vec::new();
    assert_ne!(single, wanted);
    service.put(&mut single, Field::Value, value);
    assert_eq!(single, wanted);
    let mut many = Vec::new();
    assert_ne!(many, wanted);
    service.each(&mut many, Field::Value, std::slice::from_ref(value));
    assert_eq!(many, wanted);
    let mut present = Vec::new();
    assert_ne!(present, wanted);
    service.maybe(&mut present, Field::Value, Some(value));
    assert_eq!(present, wanted);
    service.maybe(&mut present, Field::Value, None);
    assert_eq!(present, wanted);
    let pair = vec![
        ChildField {
            child: AnyNodeRef::from(value),
            field: Field::Value,
        },
        ChildField {
            child: AnyNodeRef::from(&attr.attr),
            field: Field::Attr,
        },
    ];
    let mut attribute = Vec::new();
    assert_ne!(attribute, pair);
    service.attribute_fields(attr, &mut attribute);
    assert_eq!(attribute, pair);
    let mut children = Vec::new();
    assert_ne!(children, pair);
    service.expression_child_fields(AnyNodeRef::from(expression), &mut children);
    assert_eq!(children, pair);
}

#[test]
fn succeeds() {
    check(&super::factory::new(crate::fixtures::contract::QuietKit));
    run(CASES, Word::Succeeds, subject);
}
