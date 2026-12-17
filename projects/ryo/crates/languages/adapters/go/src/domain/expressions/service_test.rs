//! The `expressions` service's cases: the nodes `go/ast` makes of a union, an instantiation, a call, a conversion, a unary expression, an interface, a field and a composite literal. Each row runs the service over the nodes of a source's tree and says the nodes it finds, in order.

use super::interface::ExpressionsServicePort;
use super::types::Conversion;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::grammar::interface::GrammarServicePort as _;
use crate::domain::grammar::types::{GrammarForm, Index};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::types::AstPieces;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading as found;
/// A source.
type Input = &'static str;
/// The kinds of the nodes the service finds over the nodes of its tree, in order.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_union_in_an_interface_is_a_field_of_binary_exprs"),
        word: Word::Succeeds,
        input: || "package p\ntype N interface {\n\t~int | ~float64 | string\n}\n",
        expect: Expect::Value("interface-type field-list field binary-expr binary-expr"),
    },
    Case {
        name: CaseName("a_type_with_one_argument_is_an_index_expr"),
        word: Word::Succeeds,
        input: || "package p\nvar a Pair[int]\n",
        expect: Expect::Value("index-expr"),
    },
    Case {
        name: CaseName("a_type_with_several_arguments_is_an_index_list_expr"),
        word: Word::Succeeds,
        input: || "package p\nvar a Pair[int, string]\n",
        expect: Expect::Value("index-list-expr"),
    },
    Case {
        name: CaseName("a_call_with_type_arguments_has_an_index_list_expr_for_its_callee"),
        word: Word::Succeeds,
        input: || "package p\nvar a = m[int, string](x)\n",
        expect: Expect::Value("call-expr index-list-expr"),
    },
    Case {
        name: CaseName("a_conversion_to_a_pointer_is_the_star_of_the_conversion"),
        word: Word::Succeeds,
        input: || "package p\nvar a = *(*[8]byte)(s)\n",
        expect: Expect::Value("star-expr call-expr"),
    },
    Case {
        name: CaseName("a_dereference_is_a_star_expr_and_any_other_unary_a_unary_expr"),
        word: Word::Succeeds,
        input: || "package p\nvar a = *p\nvar b = -q\nvar c = !r\n",
        expect: Expect::Value("star-expr unary-expr unary-expr"),
    },
    Case {
        name: CaseName("an_interface_type_holds_a_field_list"),
        word: Word::Succeeds,
        input: || "package p\nvar a interface{ m() }\n",
        expect: Expect::Value("interface-type field-list"),
    },
    Case {
        name: CaseName("an_embedded_pointer_field_is_a_field_holding_a_star_expr"),
        word: Word::Succeeds,
        input: || "package p\ntype S struct {\n\t*Base\n\tname string\n}\n",
        expect: Expect::Value("field star-expr field"),
    },
    Case {
        name: CaseName("a_parameter_that_takes_the_rest_is_a_field_holding_an_ellipsis"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(rest ...string) {}\n",
        expect: Expect::Value("field ellipsis"),
    },
    Case {
        name: CaseName("an_array_of_implicit_length_has_an_ellipsis_for_its_length"),
        word: Word::Succeeds,
        input: || "package p\nvar a = [...]int{1, 2}\n",
        expect: Expect::Value("array-type ellipsis"),
    },
    Case {
        name: CaseName("the_elements_of_a_literal_in_a_literal_are_composite_literals"),
        word: Word::Succeeds,
        input: || "package p\nvar a = [][]int{{1}, {2}}\n",
        expect: Expect::Value("composite-lit composite-lit"),
    },
];

/// The nodes the service finds over each node of the tree of `source`, as the walk asks them of it: the service of a form and no other.
fn subject(source: Input) -> Value {
    Box::leak(
        found::found_by(source, |tree, pieces| {
            let grammar = crate::domain::grammar::factory::new(QuietKit);
            let writer = crate::domain::pieces::factory::new(QuietKit, grammar.clone());
            let expressions = super::factory::new(
                QuietKit,
                grammar.clone(),
                writer.clone(),
                crate::domain::declarations::factory::new(
                    QuietKit,
                    grammar.clone(),
                    writer.clone(),
                ),
            );
            for at in (0..tree.nodes.len()).map(|n| Index(u32::try_from(n).unwrap_or(u32::MAX))) {
                let kind = grammar.form(tree, at);
                if kind == GrammarForm::Union {
                    expressions.union(tree, pieces, at);
                } else if kind == GrammarForm::GenericType {
                    expressions.generic_type(tree, pieces, at);
                } else if kind == GrammarForm::Instantiation {
                    expressions.instantiation(tree, pieces, at);
                } else if kind == GrammarForm::Call {
                    expressions.call(tree, pieces, at, Conversion::Call);
                } else if kind == GrammarForm::Conversion {
                    expressions.call(tree, pieces, at, Conversion::Written);
                } else if kind == GrammarForm::Unary {
                    expressions.unary(tree, pieces, at);
                } else if kind == GrammarForm::Interface {
                    expressions.interface(tree, pieces, at);
                } else if kind == GrammarForm::FieldDeclaration {
                    expressions.field_declaration(tree, pieces, at);
                } else if kind == GrammarForm::Variadic {
                    expressions.variadic_parameter(tree, pieces, at);
                } else if kind == GrammarForm::ImplicitArray {
                    expressions.implicit_array(tree, pieces, at);
                } else if kind == GrammarForm::Elements {
                    expressions.elements(tree, pieces, at);
                } else {
                    // Other forms belong to sibling services.
                }
            }
        })
        .into_boxed_str(),
    )
}

#[test]
fn succeeds() {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let writer = crate::domain::pieces::factory::new(QuietKit, grammar.clone());
    check(&super::factory::new(
        QuietKit,
        grammar.clone(),
        writer.clone(),
        crate::domain::declarations::factory::new(QuietKit, grammar.clone(), writer.clone()),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Check every projection against exact Go node kinds, order and byte ranges.
fn check(service: &impl ExpressionsServicePort) {
    let (terms_tree, terms_at) = found::construct(
        "package p\ntype T interface{ int | string }\n",
        GrammarForm::Union,
    );
    let mut terms_pieces = AstPieces::default();
    let expected_terms = found::placed(&[(Node::Field, 28, 40), (Node::BinaryExpr, 28, 40)]);
    assert_ne!(terms_pieces, expected_terms);
    service.union(&terms_tree, &mut terms_pieces, terms_at);
    assert_eq!(terms_pieces, expected_terms);

    let (generic_tree, generic_at) =
        found::construct("package p\nvar a Pair[int]\n", GrammarForm::GenericType);
    let mut generic_pieces = AstPieces::default();
    let expected_generic = found::placed(&[(Node::IndexExpr, 16, 25)]);
    assert_ne!(generic_pieces, expected_generic);
    service.generic_type(&generic_tree, &mut generic_pieces, generic_at);
    assert_eq!(generic_pieces, expected_generic);

    let (instantiation_tree, instantiation_at) = found::construct(
        "package p\nvar a = f[int, string]\n",
        GrammarForm::Instantiation,
    );
    let mut instantiation_pieces = AstPieces::default();
    let expected_instantiation = found::placed(&[(Node::IndexListExpr, 18, 32)]);
    assert_ne!(instantiation_pieces, expected_instantiation);
    service.instantiation(
        &instantiation_tree,
        &mut instantiation_pieces,
        instantiation_at,
    );
    assert_eq!(instantiation_pieces, expected_instantiation);

    let (callee_tree, callee_at) = found::construct("package p\nvar a = f(x)\n", GrammarForm::Call);
    let mut callee_pieces = AstPieces::default();
    let expected_callee = found::placed(&[(Node::CallExpr, 18, 22)]);
    assert_ne!(callee_pieces, expected_callee);
    service.call(
        &callee_tree,
        &mut callee_pieces,
        callee_at,
        Conversion::Call,
    );
    assert_eq!(callee_pieces, expected_callee);

    let (unary_tree, unary_at) = found::construct("package p\nvar a = -x\n", GrammarForm::Unary);
    let mut unary_pieces = AstPieces::default();
    let expected_unary = found::placed(&[(Node::UnaryExpr, 18, 20)]);
    assert_ne!(unary_pieces, expected_unary);
    service.unary(&unary_tree, &mut unary_pieces, unary_at);
    assert_eq!(unary_pieces, expected_unary);

    let (iface_tree, iface_at) =
        found::construct("package p\ntype I interface{}\n", GrammarForm::Interface);
    let mut iface_pieces = AstPieces::default();
    let expected_iface = found::placed(&[(Node::InterfaceType, 17, 28), (Node::FieldList, 26, 28)]);
    assert_ne!(iface_pieces, expected_iface);
    service.interface(&iface_tree, &mut iface_pieces, iface_at);
    assert_eq!(iface_pieces, expected_iface);

    let (field_tree, field_at) = found::construct(
        "package p\ntype S struct{ x int }\n",
        GrammarForm::FieldDeclaration,
    );
    let mut field_pieces = AstPieces::default();
    let expected_field = found::placed(&[(Node::Field, 25, 30)]);
    assert_ne!(field_pieces, expected_field);
    service.field_declaration(&field_tree, &mut field_pieces, field_at);
    assert_eq!(field_pieces, expected_field);

    let (variadic_tree, variadic_at) =
        found::construct("package p\nfunc f(v ...int) {}\n", GrammarForm::Variadic);
    let mut variadic_pieces = AstPieces::default();
    let expected_variadic = found::placed(&[(Node::Field, 17, 25), (Node::Ellipsis, 19, 25)]);
    assert_ne!(variadic_pieces, expected_variadic);
    service.variadic_parameter(&variadic_tree, &mut variadic_pieces, variadic_at);
    assert_eq!(variadic_pieces, expected_variadic);

    let (array_tree, array_at) = found::construct(
        "package p\nvar a = [...]int{1}\n",
        GrammarForm::ImplicitArray,
    );
    let mut array_pieces = AstPieces::default();
    let expected_array = found::placed(&[(Node::ArrayType, 18, 26), (Node::Ellipsis, 19, 22)]);
    assert_ne!(array_pieces, expected_array);
    service.implicit_array(&array_tree, &mut array_pieces, array_at);
    assert_eq!(array_pieces, expected_array);

    let (elements_tree, elements_at) =
        found::construct("package p\nvar a = [][]int{{1}}\n", GrammarForm::Elements);
    let mut elements_pieces = AstPieces::default();
    let expected_elements = found::placed(&[(Node::CompositeLit, 26, 29)]);
    assert_ne!(elements_pieces, expected_elements);
    service.elements(&elements_tree, &mut elements_pieces, elements_at);
    assert_eq!(elements_pieces, expected_elements);
}
