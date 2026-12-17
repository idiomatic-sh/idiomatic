//! The `declarations` service's cases: the nodes `go/ast` makes of a function, a function type, a list of parameters and a declaration. Each row runs the service over the nodes of a source's tree and says the nodes it finds, in order.

use super::interface::DeclarationsServicePort;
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
        name: CaseName("a_function_is_a_func_decl_over_a_func_type"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(a int) {}\n",
        expect: Expect::Value("func-decl func-type field"),
    },
    Case {
        name: CaseName("a_function_literal_is_a_func_lit_over_a_func_type"),
        word: Word::Succeeds,
        input: || "package p\nvar g = func(a int) {}\n",
        expect: Expect::Value("gen-decl func-lit func-type field"),
    },
    Case {
        name: CaseName("a_result_without_parentheses_is_a_field_list_of_a_field"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() int {}\n",
        expect: Expect::Value("func-decl func-type field-list field"),
    },
    Case {
        name: CaseName("results_in_parentheses_are_one_field_each"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() (n int, err error) {}\n",
        expect: Expect::Value("func-decl func-type field field"),
    },
    Case {
        name: CaseName("a_function_type_is_a_func_type_with_its_results"),
        word: Word::Succeeds,
        input: || "package p\nvar f func(int) string\n",
        expect: Expect::Value("gen-decl func-type field-list field"),
    },
    Case {
        name: CaseName("a_method_of_an_interface_is_a_field_holding_a_func_type"),
        word: Word::Succeeds,
        input: || "package p\ntype I interface {\n\tm(a int) error\n}\n",
        expect: Expect::Value("gen-decl field func-type field-list field field"),
    },
    Case {
        name: CaseName("names_that_share_a_type_are_one_field"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(a, b, c int) {}\n",
        expect: Expect::Value("func-decl func-type field"),
    },
    Case {
        name: CaseName("types_alone_find_no_field_for_the_list"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(int, string) {}\n",
        expect: Expect::Value("func-decl func-type"),
    },
    Case {
        name: CaseName("a_parameter_that_takes_the_rest_holds_an_ellipsis"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(a int, rest ...string) {}\n",
        expect: Expect::Value("func-decl func-type field field ellipsis"),
    },
    Case {
        name: CaseName("a_declaration_in_a_function_is_in_a_decl_stmt"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tvar a int\n}\n",
        expect: Expect::Value("func-decl func-type decl-stmt gen-decl"),
    },
    Case {
        name: CaseName("a_declaration_at_the_top_is_a_gen_decl_alone"),
        word: Word::Succeeds,
        input: || "package p\nvar a int\nimport \"x\"\n",
        expect: Expect::Value("gen-decl gen-decl"),
    },
];

/// The nodes the service finds over each node of the tree of `source`, as the walk asks them of it: the service of a form and no other.
fn subject(source: Input) -> Value {
    Box::leak(
        found::found_by(source, |tree, pieces| {
            let grammar = crate::domain::grammar::factory::new(QuietKit);
            let writer = crate::domain::pieces::factory::new(QuietKit, grammar.clone());
            let declarations = super::factory::new(QuietKit, grammar.clone(), writer);
            for at in (0..tree.nodes.len()).map(|n| Index(u32::try_from(n).unwrap_or(u32::MAX))) {
                let kind = grammar.form(tree, at);
                if matches!(kind, GrammarForm::Function | GrammarForm::Method) {
                    declarations.function(tree, pieces, at);
                } else if kind == GrammarForm::Closure {
                    declarations.closure(tree, pieces, at);
                } else if kind == GrammarForm::Signature {
                    declarations.signature(tree, pieces, at);
                } else if kind == GrammarForm::MethodElement {
                    declarations.method_element(tree, pieces, at);
                } else if matches!(kind, GrammarForm::Declaration | GrammarForm::Import) {
                    declarations.declaration(tree, pieces, at);
                } else if kind == GrammarForm::Parameters {
                    let _grouping = declarations.fields(tree, pieces, at);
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
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Check every projection against exact Go node kinds, order and byte ranges.
fn check(service: &impl DeclarationsServicePort) {
    let (function_tree, function_at) =
        found::construct("package p\nfunc f() {}\n", GrammarForm::Function);
    let mut function_pieces = AstPieces::default();
    let expected_function = found::placed(&[(Node::FuncDecl, 10, 21), (Node::FuncType, 10, 18)]);
    assert_ne!(function_pieces, expected_function);
    service.function(&function_tree, &mut function_pieces, function_at);
    assert_eq!(function_pieces, expected_function);

    let (closure_tree, closure_at) =
        found::construct("package p\nvar f = func() {}\n", GrammarForm::Closure);
    let mut closure_pieces = AstPieces::default();
    let expected_closure = found::placed(&[(Node::FuncLit, 18, 27), (Node::FuncType, 18, 24)]);
    assert_ne!(closure_pieces, expected_closure);
    service.closure(&closure_tree, &mut closure_pieces, closure_at);
    assert_eq!(closure_pieces, expected_closure);

    let (signature_tree, signature_at) =
        found::construct("package p\nvar f func(int)\n", GrammarForm::Signature);
    let mut signature_pieces = AstPieces::default();
    let expected_signature = found::placed(&[(Node::FuncType, 16, 25)]);
    assert_ne!(signature_pieces, expected_signature);
    service.signature(&signature_tree, &mut signature_pieces, signature_at);
    assert_eq!(signature_pieces, expected_signature);

    let (method_tree, method_at) = found::construct(
        "package p\ntype I interface{ F() }\n",
        GrammarForm::MethodElement,
    );
    let mut method_pieces = AstPieces::default();
    let expected_method = found::placed(&[(Node::Field, 28, 31), (Node::FuncType, 29, 31)]);
    assert_ne!(method_pieces, expected_method);
    service.method_element(&method_tree, &mut method_pieces, method_at);
    assert_eq!(method_pieces, expected_method);

    let (variadic_tree, variadic_at) =
        found::construct("package p\nfunc f(v ...int) {}\n", GrammarForm::Variadic);
    let mut variadic_pieces = AstPieces::default();
    let expected_variadic = found::placed(&[(Node::Ellipsis, 19, 25)]);
    assert_ne!(variadic_pieces, expected_variadic);
    service.variadic(&variadic_tree, &mut variadic_pieces, variadic_at);
    assert_eq!(variadic_pieces, expected_variadic);

    let (declaration_tree, declaration_at) =
        found::construct("package p\nvar x int\n", GrammarForm::Declaration);
    let mut declaration_pieces = AstPieces::default();
    let expected_declaration = found::placed(&[(Node::GenDecl, 10, 19)]);
    assert_ne!(declaration_pieces, expected_declaration);
    service.declaration(&declaration_tree, &mut declaration_pieces, declaration_at);
    assert_eq!(declaration_pieces, expected_declaration);

    let (fields_tree, fields_at) =
        found::construct("package p\nfunc f(v int) {}\n", GrammarForm::Parameters);
    let mut fields_pieces = AstPieces::default();
    assert_eq!(
        service.fields(&fields_tree, &mut fields_pieces, fields_at),
        super::types::Grouping::Grouped
    );
    assert_eq!(fields_pieces, found::placed(&[(Node::Field, 17, 22)]));
}
