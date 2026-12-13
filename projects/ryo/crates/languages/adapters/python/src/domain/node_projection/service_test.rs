//! The `node_projection` service's cases: the field a token fills under the node that holds it, and what a walked file answers for an id.

use super::interface::{
    IndexNodes as _, NodeLookup as _, NodeProjection as _, NodeTraversal as _, NodeWords as _,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::node_projection::types::Numbered;
use crate::domain::tokens::types::Token;
use crate::fixtures::syntax_files::with_file;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{AnyNodeRef, Expr, Stmt};
use ryo_language::{CellWord, Cells, CellsService, FileId, NodeId, Position};

/// What a case asks.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// Exercise nonstandard node and field projections.
    Projections,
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
        name: CaseName("selected_node_and_field_encodings_are_used_in_both_directions"),
        word: Word::Succeeds,
        input: || Asked::Projections,
        expect: Expect::Value("projected"),
    },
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

fn subject(asked: Input) -> Result<Value, Failure> {
    let nodes = crate::python_nodes(&crate::fixtures::contract::QuietKit);
    match asked {
        Asked::Projections => {
            projections();
            Ok("projected")
        }
        Asked::Token(source, kind, named) => {
            let parsed = ruff_python_parser::parse_module(source).map_err(|_refused| ())?;
            let expression = first_expression(&parsed.syntax().body).ok_or(())?;
            Ok(nodes
                .token_field(AnyNodeRef::from(expression), kind, named)
                .into())
        }
        Asked::Ids(source) => {
            let mut found = String::new();
            with_file(source, &mut |file| {
                for Numbered { id, node } in nodes.typed_nodes(file) {
                    if nodes.id_of(node) != Some(id) || nodes.node_at(file, id).is_none() {
                        found.push_str("a node does not answer its id; ");
                    }
                }
                let last = nodes
                    .typed_nodes(file)
                    .filter(|each| matches!(each.node, AnyNodeRef::ExprName(_)))
                    .last()
                    .map_or(Position::from(0), |each| each.id);
                found.push_str(<&str>::from(nodes.written(file, last)));
            });
            Ok(Box::leak(found.into_boxed_str()))
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// Swap the two halves of the standard node representation so both reads
/// and writes have to use the supplied codec.
#[derive(Clone, Copy)]
struct SwappedCells;

impl Cells for SwappedCells {
    fn to_bits(&self, value: ryo_language::Value) -> CellWord {
        CellsService.to_bits(value)
    }
    fn decode(&self, kind: ryo_language::CellKind, word: CellWord) -> ryo_language::Value {
        CellsService.decode(kind, word)
    }
    fn node_id(&self, file: FileId, position: Position) -> NodeId {
        NodeId::from(u64::from(CellsService.node_id(file, position)).rotate_left(32))
    }
    fn node_file(&self, node: NodeId) -> FileId {
        CellsService.node_file(NodeId::from(u64::from(node).rotate_right(32)))
    }
    fn node_position(&self, node: NodeId) -> Position {
        CellsService.node_position(NodeId::from(u64::from(node).rotate_right(32)))
    }
    fn diagnostic_id(&self, file: FileId, ordinal: ryo_language::ChildOrdinal) -> NodeId {
        NodeId::from(u64::from(CellsService.diagnostic_id(file, ordinal)).rotate_left(32))
    }
    fn location(&self, span: ryo_language::ByteSpan) -> ryo_language::Locatedness {
        CellsService.location(span)
    }
}

/// A small vocabulary with an identifier at code one.
#[derive(Clone, Copy)]
struct SelectedLabels;

use crate::domain::labels::types::Field;
impl crate::domain::labels::interface::Labels for SelectedLabels {
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode {
        ryo_language::FieldCode::from(u16::from(field == Field::Id))
    }
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static> {
        ryo_language::NameText::from(if field == Field::Id {
            "selected-id"
        } else {
            "none"
        })
    }
    fn fields(&self) -> impl Iterator<Item = Field> {
        [Field::None, Field::Id].into_iter()
    }
}

impl crate::domain::labels::interface::OrderedFieldNames for SelectedLabels {
    fn names(&self) -> ryo_language::FieldNames {
        use crate::domain::labels::interface::Labels as _;
        ryo_language::FieldNames(self.fields().map(|field| self.field_name(field)).collect())
    }
}

/// Verify key validation, row projection and token labels against the selected dependencies.
fn projections() {
    use super::interface::{NodeIdentity as _, NodePositions as _, NodeRows as _};
    use crate::domain::labels::interface::OrderedFieldNames as _;
    let labels = SelectedLabels;
    let reader = super::service::NodeProjectionService::new(
        SwappedCells,
        labels,
        crate::fixtures::contract::QuietKit,
    );
    let vocabulary = labels.names();
    with_file("x = 1\n", &mut |file| {
        let name = file
            .nodes
            .iter()
            .copied()
            .find(|node| matches!(node, AnyNodeRef::ExprName(_)))
            .expect("assignment target");
        let field = reader.token_field(name, TokenKind::Identifier, Token::Name);
        assert_eq!(field, Field::Id);
        let code = u16::from(reader.field_code(field));
        assert_eq!(code, 1);
        assert_eq!(
            vocabulary.0.get(usize::from(code)),
            Some(&ryo_language::NameText::from("selected-id"))
        );
        let position = Position::from(1_u32);
        let numbered = crate::domain::node_projection::types::SyntaxFile {
            file: FileId::from(12_u32),
            ..*file
        };
        let id = reader.node_cell(&numbered, position);
        assert_eq!(u64::from(id), (1_u64 << 32_u32) | 12_u64);
        let native = crate::python_nodes(&crate::fixtures::contract::QuietKit);
        let standard = native.node_cell(&numbered, position);
        assert_eq!(u64::from(standard), (12_u64 << 32_u32) | 1_u64);
        assert_eq!(
            reader.keyed_id(numbered.file, CellWord::from(u64::from(standard))),
            None
        );
        let key = CellWord::from(u64::from(id));
        assert_eq!(reader.keyed_id(numbered.file, key), Some(position));
        assert_eq!(reader.keyed_id(file.file, key), None);
    });
}
