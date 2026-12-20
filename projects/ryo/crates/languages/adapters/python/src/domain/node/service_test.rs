//! The `node` service's cases: the field a token fills under the node that holds it, and what a walked file answers for an id.
use super::interface::NodeServicePort;
use super::types::{NodePosition, TypedNodes, WalkedAst, WalkedAstView};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::{self as syntax_files, contracts};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{AnyNodeRef, Expr, PySourceType, Stmt};
use ruff_python_parser::ParseOptions;
use ryo_language::ByteSpan;
use ryo_language::CellWord;
use ryo_language::Count;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;

mod coordinates;

/// What a case asks.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// The field of a token of this kind and name under the first expression of this source.
    Token(&'static str, TokenKind, Token),
    /// Whether every node of this source's walked file answers its own id, and what the last name of the file is written as.
    Ids(&'static str),
}

type Input = Asked;
/// The name of the field, or the text found.
type Value = &'static str;
/// A source that holds no expression statement, or that is not walked.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_name_s_identifier_fills_id"),
        word: Word::Succeeds,
        input: || Asked::Token("x\n", TokenKind::Identifier, Token::Name),
        expect: Expect::Value("id"),
    },
    Case {
        name: CaseName("an_operation_s_operator_fills_op"),
        word: Word::Succeeds,
        input: || Asked::Token("(a + b)\n", TokenKind::Plus, Token::Plus),
        expect: Expect::Value("op"),
    },
    Case {
        name: CaseName("a_bracket_of_an_operation_fills_no_field"),
        word: Word::Succeeds,
        input: || Asked::Token("(a + b)\n", TokenKind::Lpar, Token::Lpar),
        expect: Expect::Value("none"),
    },
    Case {
        name: CaseName("every_node_answers_its_id_and_its_text"),
        word: Word::Succeeds,
        input: || Asked::Ids("first = 1\nsecond = first\n"),
        expect: Expect::Value("first"),
    },
];

/// The first expression statement's expression of a parsed source.
fn first_expression(body: &[Stmt]) -> Option<&Expr> {
    body.iter().find_map(|statement| {
        if let Stmt::Expr(expression) = statement {
            Some(expression.value.as_ref())
        } else {
            None
        }
    })
}

fn subject(service: &impl NodeServicePort, asked: Input) -> Result<Value, Failure> {
    match asked {
        Asked::Token(source, kind, named) => {
            let parsed = ruff_python_parser::parse_module(source).map_err(|_refused| ())?;
            let expression = first_expression(&parsed.syntax().body).ok_or(())?;
            Ok(service
                .token_field(AnyNodeRef::from(expression), kind, named)
                .into())
        }
        Asked::Ids(source) => {
            let mut found = String::new();
            syntax_files::with_file(source, &mut |file| {
                for Numbered { id, node } in service.typed_nodes(file) {
                    if service.id_of(node) != NodePosition::Present(id)
                        || service.node_at(file, id) == FoundNode::Absent
                    {
                        found.push_str("a node does not answer its id; ");
                    }
                }
                let last = service
                    .typed_nodes(file)
                    .filter(|each| matches!(each.node, AnyNodeRef::ExprName(_)))
                    .last()
                    .map_or(Position::from(0), |each| each.id);
                found.push_str(<&str>::from(service.written(file, last)));
            });
            Ok(Box::leak(found.into_boxed_str()))
        }
    }
}

/// Check coordinate and lookup round trips through the selected implementation.
fn check(service: &impl NodeServicePort) {
    let source = "value = other\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = fixture.file();
    let [module, assignment, target, value] = file.nodes else {
        panic!("an assignment with two names")
    };
    let expected = [*module, *assignment, *target, *value];
    let numbered = [0, 1, 2, 3].map(|index: usize| Numbered {
        id: Position::from(u32::try_from(index).expect("small fixture")),
        node: expected[index],
    });
    let names = [numbered[2], numbered[3]];
    let kind = Kind::Node(Node::Name);
    let id = Position::from(3);
    let key = CellWord::from(u64::from(contracts::node(3)));
    let span = ByteSpan {
        start: Offset::from(8),
        end: Offset::from(13),
    };
    let text = NameText::from("other");
    let mut words = contracts::projection_words();
    let interned = contracts::symbol(&mut words, "other");
    assert_eq!(service.id_of(*value), NodePosition::Present(id));
    assert_eq!(service.table_id(file.tree.segments, id), id);
    assert_eq!(
        service.place_of_id(file.tree, id),
        NodePosition::Present(id)
    );
    assert_eq!(service.keyed_id(file.file, key), NodePosition::Present(id));
    assert_eq!(
        service.keyed_place(file.file, file.tree, key),
        NodePosition::Present(id)
    );
    assert_eq!(service.keyed_node(&file, key), NodePosition::Present(id));
    // Four nodes, two names, two spaces, equals and newline.
    assert_eq!(service.own_end(&file), Position::from(10));
    assert_eq!(service.node_at(&file, id), FoundNode::Present(*value));
    assert_eq!(service.typed_nodes(&file).collect::<Vec<_>>(), numbered);
    assert_eq!(
        service.nodes_of_kind(&file, kind).collect::<Vec<_>>(),
        names
    );
    assert_eq!(service.semantic_node(&file, id), FoundNode::Present(*value));
    assert_eq!(
        service
            .semantic_nodes_of_kind(&file, kind)
            .collect::<Vec<_>>(),
        names
    );
    assert_eq!(service.span_at(&file, id), span);
    assert_eq!(service.node_cell(&file, id), contracts::node(3));
    assert_eq!(service.text_between(&file, span.start, span.end), text);
    assert_eq!(service.written(&file, id), text);
    assert_eq!(
        crate::domain::model_names::interface::NameBatchServicePort::word(
            &contracts::spelling(),
            &mut words,
            text
        ),
        interned
    );
    assert_eq!(
        service.token_field(*value, TokenKind::Identifier, Token::Name),
        Field::Id
    );
    let scopes = [Position::from(1); 4];
    assert_eq!(service.scope_id(&file, &scopes, id), Position::from(1));

    let mut nodes = TypedNodes::default();
    assert_ne!(nodes.0, expected);
    service.collect_mod_nodes(parsed.syntax(), &mut nodes);
    assert_eq!(nodes.0, expected);

    check_embedded_expression(service);

    let ast = WalkedAst {
        module: Some(parsed.syntax().clone()),
        embedded: Vec::new(),
        node_count: Count::from(4_usize),
        parents: file.tree.parents.to_vec(),
        ends: file.tree.ends.to_vec(),
        segments: Vec::new(),
        annotations: file.tree.annotations,
        declarations: file.tree.declarations,
        recovered: None,
        completeness: file.completeness,
    };
    assert_eq!(service.index_ast(WalkedAstView::from(&ast)).nodes, expected);

    check_round_trips(service);
}

fn check_embedded_expression(service: &impl NodeServicePort) {
    let exprs = [ruff_python_parser::parse_expression("T")
        .expect("annotation")
        .into_syntax()];
    let expression = [AnyNodeRef::from(exprs[0].body.as_ref())];
    let mut embedded = TypedNodes::default();
    assert_ne!(embedded.0, expression);
    service.collect_expr_nodes(&exprs, &mut embedded);
    assert_eq!(embedded.0, expression);
}

fn check_round_trips(service: &impl NodeServicePort) {
    syntax_files::with_file("value = 42\n", &mut |file| {
        let mut count = 0_usize;
        for Numbered { id, node } in service.typed_nodes(file) {
            assert_eq!(service.id_of(node), NodePosition::Present(id));
            let NodePosition::Present(place) = service.place_of_id(file.tree, id) else {
                panic!("original position");
            };
            assert_eq!(service.table_id(file.tree.segments, place), id);
            let key = CellWord::from(u64::from(service.node_cell(file, id)));
            assert_eq!(service.keyed_node(file, key), NodePosition::Present(id));
            assert_eq!(
                service.keyed_id(ryo_language::FileId::from(1), key),
                NodePosition::Absent
            );
            count += 1;
        }
        assert!(count > 0);
    });
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        ryo_provider_fixtures::cells(QuietKit),
        QuietKit,
    ));
    let service = super::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit);
    cases::run(CASES, Word::Succeeds, |input| subject(&service, input));
}
