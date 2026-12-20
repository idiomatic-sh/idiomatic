//! Verify Go name resolution and row projection through the worker's contract.

use super::interface::GoNamesServicePort;
use super::types::{Blankness, Dottedness, Unresolved};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::GoFillScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::CallArgumentRow;
use ryo_language::Element;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::StaticCallRow;
use ryo_language::StaticImportRow;
use ryo_language::StringLiteralRow;
use ryo_language::TermsServicePort as _;
use ryo_language::UnknownReason;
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
            ryo_provider_fixtures::terms(QuietKit).unknown_symbol(UnknownReason::from(code))
                == symbol
        })
        .expect("Go unknown reason")
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::terms(QuietKit),
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(QuietKit),
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
    ));
}

fn check(service: &impl GoNamesServicePort) {
    let source = b"// Package p\npackage p\nimport f \"fmt\"\nfunc run(x int) { f.Print(x) }\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);
    let seeded = reading::seeded(["f", "fmt", "f.Print", "x", " Package p"]);
    let [alias, path, callee, argument, comment] = seeded.1;
    let mut dictionary = seeded.0;
    let mut scratch = GoFillScratch::default();
    let words = reading::words(&mut dictionary, &mut scratch);
    let import = node(Node::ImportSpec, 0);
    let literal = node(Node::BasicLit, 0);
    let function = node(Node::FuncDecl, 0);
    let call = node(Node::CallExpr, 0);
    let selector = node(Node::SelectorExpr, 0);
    let x = node(Node::Ident, 7);
    let doc = reading::position(&tree, Kind::Token(Token::Comment), 0);
    assert_eq!(service.comment_text(&tree, &words, doc), comment);
    assert_eq!(service.documentation(&tree, doc), Flag::Raised);
    let root = reading::node_cell(&tree, node(Node::File, 0));
    let owner = reading::node_cell(&tree, function);
    let imported = StaticImportRow {
        occurrence: reading::node_cell(&tree, import),
        owner: root,
        binding: alias,
        target: path,
        file: tree.file,
        span: Element::from((tree.table, import)).span,
    };
    let invocation = StaticCallRow {
        occurrence: reading::node_cell(&tree, call),
        owner,
        target: callee,
        file: tree.file,
        span: Element::from((tree.table, selector)).span,
    };
    let passed = CallArgumentRow {
        call: reading::node_cell(&tree, call),
        position: Integer::from(0_i64),
        expression: reading::node_cell(&tree, x),
        passes: argument,
        file: tree.file,
        span: Element::from((tree.table, x)).span,
    };
    let quoted = StringLiteralRow {
        occurrence: reading::node_cell(&tree, literal),
        owner: root,
        value: path,
        file: tree.file,
        span: Element::from((tree.table, literal)).span,
        import: Flag::Raised,
    };
    assert_eq!(
        service.unknown(Unresolved::NotText),
        ryo_provider_fixtures::terms(QuietKit).unknown_symbol(UnknownReason::from(35))
    );
    assert_eq!(service.named(&words, NameText::from("fmt")), path);
    assert_eq!(
        service.name_of(&tree, &words, x),
        super::types::ResolvedSymbol::Present(argument)
    );
    assert_eq!(service.blankness(&tree, x), Blankness::Named);
    assert_eq!(service.dottedness(&tree, selector), Dottedness::Dotted);
    assert_eq!(
        service.dotted(&tree, &words, selector),
        super::types::ResolvedSymbol::Present(callee)
    );
    assert_eq!(
        service.base_of(&tree, &words, selector),
        super::types::ResolvedSymbol::Present(callee)
    );
    assert_eq!(
        service.embedded_name(&tree, &words, x),
        super::types::ResolvedSymbol::Present(argument)
    );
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
