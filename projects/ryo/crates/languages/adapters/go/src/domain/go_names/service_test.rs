//! Verify Go name resolution and row projection through the worker's contract.

use super::interface::GoNamesServicePort;
use super::types::{Blankness, Dottedness, Unresolved};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, seeded, tree_of, walked, words};
use ryo_language::{NameText, Terms as _, UnknownReason};

type Input = Unresolved;
type Value = u8;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("dynamic_call"),
        word: Word::Succeeds,
        input: || Unresolved::DynamicCallee,
        expect: Expect::Value(32),
    },
    Case {
        name: CaseName("unnamed_parameter"),
        word: Word::Succeeds,
        input: || Unresolved::Unnamed,
        expect: Expect::Value(36),
    },
    Case {
        name: CaseName("ambiguous_key"),
        word: Word::Succeeds,
        input: || Unresolved::AmbiguousKey,
        expect: Expect::Value(37),
    },
];

fn subject(reason: Input) -> Value {
    let service = crate::fixtures::contracts::names();
    let symbol = service.unknown(reason);
    (32..=37)
        .find(|&code| {
            ryo_language::TermsService.unknown_symbol(UnknownReason::from(code)) == symbol
        })
        .expect("Go unknown reason")
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    check(&super::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::TermsService,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(
            QuietKit,
            crate::domain::literals::service::LiteralsService,
        ),
        crate::domain::scope_lookup::factory::new(QuietKit),
    ));
}

fn check(service: &impl GoNamesServicePort) {
    let source = b"// Package p\npackage p\nimport f \"fmt\"\nfunc run(x int) { f.Print(x) }\n";
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);
    let node = |kind, index| position(&tree, Kind::Node(kind), index);
    let seeded = seeded(["f", "fmt", "f.Print", "x", " Package p"]);
    let [alias, path, callee, argument, comment] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = crate::domain::file_view::types::GoFillScratch::default();
    let words = words(&mut dictionary, &mut scratch);
    let import = node(Node::ImportSpec, 0);
    let literal = node(Node::BasicLit, 0);
    let function = node(Node::FuncDecl, 0);
    let call = node(Node::CallExpr, 0);
    let selector = node(Node::SelectorExpr, 0);
    let x = node(Node::Ident, 7);
    let doc = position(
        &tree,
        Kind::Token(crate::domain::tokens::types::Token::Comment),
        0,
    );
    assert_eq!(service.comment_text(&tree, &words, doc), comment);
    assert_eq!(
        service.documentation(&tree, doc),
        ryo_language::Flag::Raised
    );
    let root = node_cell(&tree, node(Node::File, 0));
    let owner = node_cell(&tree, function);
    let imported = ryo_language::StaticImportRow {
        occurrence: node_cell(&tree, import),
        owner: root,
        binding: alias,
        target: path,
        file: tree.file,
        span: span_of(&tree, import),
    };
    let invocation = ryo_language::StaticCallRow {
        occurrence: node_cell(&tree, call),
        owner,
        target: callee,
        file: tree.file,
        span: span_of(&tree, selector),
    };
    let passed = ryo_language::CallArgumentRow {
        call: node_cell(&tree, call),
        position: ryo_language::Integer::from(0_i64),
        expression: node_cell(&tree, x),
        passes: argument,
        file: tree.file,
        span: span_of(&tree, x),
    };
    let quoted = ryo_language::StringLiteralRow {
        occurrence: node_cell(&tree, literal),
        owner: root,
        value: path,
        file: tree.file,
        span: span_of(&tree, literal),
        import: ryo_language::Flag::Raised,
    };
    assert_eq!(
        service.unknown(Unresolved::NotText),
        ryo_language::TermsService.unknown_symbol(UnknownReason::from(35))
    );
    assert_eq!(service.named(&words, NameText::from("fmt")), path);
    assert_eq!(service.name_of(&tree, &words, x), Some(argument));
    assert_eq!(service.blankness(&tree, x), Blankness::Named);
    assert_eq!(service.dottedness(&tree, selector), Dottedness::Dotted);
    assert_eq!(service.dotted(&tree, &words, selector), Some(callee));
    assert_eq!(service.base_of(&tree, &words, selector), Some(callee));
    assert_eq!(service.embedded_name(&tree, &words, x), Some(argument));
    assert_eq!(service.import_binding(&tree, &words, import), alias);
    assert_eq!(
        service
            .static_import_rows(&tree, &words)
            .collect::<Vec<_>>(),
        [imported]
    );
    assert_eq!(
        service.static_call_rows(&tree, &words).collect::<Vec<_>>(),
        [invocation]
    );
    assert_eq!(
        service
            .call_argument_rows(&tree, &words)
            .collect::<Vec<_>>(),
        [passed]
    );
    assert_eq!(
        service
            .string_literal_rows(&tree, &words)
            .collect::<Vec<_>>(),
        [quoted]
    );
}
