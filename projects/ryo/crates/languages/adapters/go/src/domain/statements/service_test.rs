//! The `statements` service's cases: the nodes `go/ast` makes of a switch, a select, a type switch, a loop, a receive, a label and a jump. Each row runs the service over the nodes of a source's tree and says the nodes it finds, in order.

use super::interface::StatementsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::grammar::interface::GrammarServicePort as _;
use crate::domain::grammar::types::{GrammarForm, Index};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;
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
        name: CaseName("a_switch_holds_its_clauses_in_a_block"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tswitch x {\n\tcase 1:\n\tdefault:\n\t}\n}\n",
        expect: Expect::Value("switch-stmt block-stmt"),
    },
    Case {
        name: CaseName("a_select_holds_its_clauses_in_a_block_and_its_receive_is_an_expr_stmt"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tselect {\n\tcase <-c:\n\tdefault:\n\t}\n}\n",
        expect: Expect::Value("select-stmt block-stmt expr-stmt"),
    },
    Case {
        name: CaseName("a_type_switch_has_the_assignment_and_the_assertion"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tswitch t := x.(type) {\n\t}\n}\n",
        expect: Expect::Value("type-switch-stmt block-stmt assign-stmt type-assert-expr"),
    },
    Case {
        name: CaseName("a_type_switch_with_no_name_has_an_expression_statement"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tswitch x.(type) {\n\t}\n}\n",
        expect: Expect::Value("type-switch-stmt block-stmt expr-stmt type-assert-expr"),
    },
    Case {
        name: CaseName("a_loop_is_a_for_stmt_and_a_range_is_a_range_stmt"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tfor i := 0; i < 1; i++ {\n\t}\n\tfor range x {\n\t}\n}\n",
        expect: Expect::Value("for-stmt range-stmt"),
    },
    Case {
        name: CaseName("a_receive_that_assigns_is_an_assign_stmt"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tselect {\n\tcase v := <-c:\n\tcase <-d:\n\t}\n}\n",
        expect: Expect::Value("select-stmt block-stmt assign-stmt expr-stmt"),
    },
    Case {
        name: CaseName("a_label_with_no_statement_has_an_empty_statement"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\nL:\n}\n",
        expect: Expect::Value("labeled-stmt empty-stmt"),
    },
    Case {
        name: CaseName("a_label_holds_the_statement_after_it"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\nL:\n\tx++\n}\n",
        expect: Expect::Value("labeled-stmt"),
    },
    Case {
        name: CaseName("a_jump_is_a_branch_stmt"),
        word: Word::Succeeds,
        input: || "package p\nfunc f() {\n\tfor {\n\t\tbreak\n\t\tcontinue\n\t}\n\tgoto L\n}\n",
        expect: Expect::Value("for-stmt branch-stmt branch-stmt branch-stmt"),
    },
];

/// The nodes the service finds over each node of the tree of `source`, as the walk asks them of it: the service of a form and no other.
fn subject(source: Input) -> Value {
    Box::leak(
        found::found_by(source, |tree, pieces| {
            let grammar = crate::domain::grammar::factory::new(QuietKit);
            let writer = crate::domain::pieces::factory::new(QuietKit, grammar.clone());
            let statements = super::factory::new(QuietKit, grammar.clone(), writer);
            for at in (0..tree.nodes.len()).map(|n| Index(u32::try_from(n).unwrap_or(u32::MAX))) {
                let kind = grammar.form(tree, at);
                if kind == GrammarForm::Switch {
                    statements.clauses(tree, pieces, Node::SwitchStmt, at);
                } else if kind == GrammarForm::Select {
                    statements.clauses(tree, pieces, Node::SelectStmt, at);
                } else if kind == GrammarForm::TypeSwitch {
                    statements.type_switch(tree, pieces, at);
                } else if kind == GrammarForm::Loop {
                    statements.repetition(tree, pieces, at);
                } else if kind == GrammarForm::Receive {
                    statements.receive(tree, pieces, at);
                } else if kind == GrammarForm::Labeled {
                    statements.labeled(tree, pieces, at);
                } else if let GrammarForm::Branch(jump) = kind {
                    statements.branch(tree, pieces, at, jump);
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
fn check(service: &impl StatementsServicePort) {
    let (clauses_tree, clauses_at) =
        found::construct("package p\nfunc f() { switch x {} }\n", GrammarForm::Switch);
    let mut clauses_pieces = AstPieces::default();
    let expected_clauses = found::placed(&[(Node::SwitchStmt, 21, 32), (Node::BlockStmt, 30, 32)]);
    assert_ne!(clauses_pieces, expected_clauses);
    service.clauses(
        &clauses_tree,
        &mut clauses_pieces,
        Node::SwitchStmt,
        clauses_at,
    );
    assert_eq!(clauses_pieces, expected_clauses);

    let (switch_tree, switch_at) = found::construct(
        "package p\nfunc f() { switch x.(type) {} }\n",
        GrammarForm::TypeSwitch,
    );
    let mut switch_pieces = AstPieces::default();
    let expected_switch = found::placed(&[
        (Node::TypeSwitchStmt, 21, 39),
        (Node::BlockStmt, 37, 39),
        (Node::ExprStmt, 28, 36),
        (Node::TypeAssertExpr, 28, 36),
    ]);
    assert_ne!(switch_pieces, expected_switch);
    service.type_switch(&switch_tree, &mut switch_pieces, switch_at);
    assert_eq!(switch_pieces, expected_switch);

    let (loop_stmt_tree, loop_stmt_at) = found::construct(
        "package p\nfunc f() { for range a {} }\n",
        GrammarForm::Loop,
    );
    let mut loop_stmt_pieces = AstPieces::default();
    let expected_loop_stmt = found::placed(&[(Node::RangeStmt, 21, 35)]);
    assert_ne!(loop_stmt_pieces, expected_loop_stmt);
    service.repetition(&loop_stmt_tree, &mut loop_stmt_pieces, loop_stmt_at);
    assert_eq!(loop_stmt_pieces, expected_loop_stmt);

    let (receive_tree, receive_at) = found::construct(
        "package p\nfunc f() { select {case <-c:} }\n",
        GrammarForm::Receive,
    );
    let mut receive_pieces = AstPieces::default();
    let expected_receive = found::placed(&[(Node::ExprStmt, 34, 37)]);
    assert_ne!(receive_pieces, expected_receive);
    service.receive(&receive_tree, &mut receive_pieces, receive_at);
    assert_eq!(receive_pieces, expected_receive);

    let (labeled_tree, labeled_at) =
        found::construct("package p\nfunc f() { L: x++ }\n", GrammarForm::Labeled);
    let mut labeled_pieces = AstPieces::default();
    let expected_labeled = found::placed(&[(Node::LabeledStmt, 21, 27)]);
    assert_ne!(labeled_pieces, expected_labeled);
    service.labeled(&labeled_tree, &mut labeled_pieces, labeled_at);
    assert_eq!(labeled_pieces, expected_labeled);

    let (jump_tree, jump_at) = found::construct(
        "package p\nfunc f() { goto L }\n",
        GrammarForm::Branch(Token::Goto),
    );
    let mut jump_pieces = AstPieces::default();
    let expected_jump = found::placed(&[(Node::BranchStmt, 21, 27)]);
    assert_ne!(jump_pieces, expected_jump);
    service.branch(&jump_tree, &mut jump_pieces, jump_at, Token::Goto);
    assert_eq!(jump_pieces, expected_jump);
}
