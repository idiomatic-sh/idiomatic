//! The `node` service's cases: the field a token fills under the node that holds it, and what a walked file answers for an id.

use super::interface::{
    IndexNodes as _, Node as _, NodeLookup as _, NodeTraversal as _, NodeWords as _,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::node::types::Numbered;
use crate::domain::tokens::types::Token;
use crate::fixtures::syntax_files::with_file;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{AnyNodeRef, Expr, Stmt};
use ryo_language::Position;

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
    let nodes = crate::python_nodes();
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

/// Use the high half for the local position and the low half for the file.
#[derive(Clone, Copy)]
struct SwappedCells;

impl super::interface::NodeCells for SwappedCells {
    fn encode_node(&self, file: ryo_language::FileId, position: Position) -> ryo_language::NodeId {
        ryo_language::NodeId::from(
            (u64::from(u32::from(position)) << 32_u32) | u64::from(u32::from(file)),
        )
    }

    fn decode_position(&self, node: ryo_language::NodeId) -> Position {
        Position::from(u32::try_from(u64::from(node) >> 32_u32).expect("upper half"))
    }
}

/// A small vocabulary with an identifier at code one.
#[derive(Clone, Copy)]
struct SelectedLabels;

use crate::domain::labels::types::Field;
impl crate::domain::labels::interface::Labels for SelectedLabels {
    type Vocabulary<I: ryo_language::Instruments> =
        crate::domain::labels::types::OrderedFields<I, Self>;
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

/// Verify key validation, row projection and token labels against the selected dependencies.
fn projections() {
    use super::interface::{NodeIdentity as _, NodePositions as _, NodeRows as _};
    use crate::domain::labels::{interface::OrderedFieldNames as _, types::OrderedFields};
    use ryo_language::{CellWord, FileId};
    let labels = SelectedLabels;
    let reader = super::service::NodeService::new(SwappedCells, labels);
    let vocabulary = OrderedFields {
        labels,
        instruments: crate::fixtures::contract::QuietKit,
    }
    .names();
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
        let id = reader.node_cell(file, position);
        assert_eq!(u64::from(id), 1_u64 << 32_u32);
        let key = CellWord::from(u64::from(id));
        assert_eq!(reader.keyed_id(file.file, key), Some(position));
        assert_eq!(reader.keyed_id(FileId::from(1_u32), key), None);
    });
}
