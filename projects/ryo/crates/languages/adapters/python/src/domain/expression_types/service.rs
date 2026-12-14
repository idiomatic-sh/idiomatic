//! The `expression_types` service: basic type inclusion, union, and binary operator inference.

use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::service::{category_of, kind_of};
use ryo_language::TreeRead as _;

use crate::domain::model_names::service::ModelNamesService;

use super::interface::ExpressionTypes;
use crate::domain::expression_types::types::{BasicType, Resolution, TypeInclusion};

/// Check whether the left type is included in the right type.
fn subtype(left: BasicType, right: BasicType) -> TypeInclusion {
    if left == right
        || matches!(
            (left, right),
            (
                BasicType::Boolean,
                BasicType::Integer | BasicType::Float | BasicType::Complex
            ) | (BasicType::Integer, BasicType::Float | BasicType::Complex)
                | (BasicType::Float, BasicType::Complex)
        )
    {
        TypeInclusion::Included
    } else {
        TypeInclusion::Separate
    }
}

use crate::domain::nodes::types::Node;

/// The `expression_types` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionTypesService;

impl ExpressionTypes for ExpressionTypesService {
    fn union(&self, left: Resolution, right: Resolution) -> Resolution {
        match (left, right) {
            (Resolution::TypeError, _) | (_, Resolution::TypeError) => Resolution::TypeError,
            (Resolution::Unknown, _) | (_, Resolution::Unknown) => Resolution::Unknown,
            (Resolution::Atom(left_kind), Resolution::Atom(right_kind)) => {
                if subtype(left_kind, right_kind) == TypeInclusion::Included {
                    Resolution::Atom(right_kind)
                } else if subtype(right_kind, left_kind) == TypeInclusion::Included {
                    Resolution::Atom(left_kind)
                } else {
                    Resolution::Union(vec![left_kind, right_kind])
                }
            }
            (Resolution::Atom(left_kind), Resolution::Union(mut right_types)) => {
                if !right_types
                    .iter()
                    .any(|candidate| subtype(left_kind, *candidate) == TypeInclusion::Included)
                {
                    right_types.push(left_kind);
                }
                Resolution::Union(right_types)
            }
            (Resolution::Union(mut left_types), Resolution::Atom(right_kind)) => {
                if !left_types
                    .iter()
                    .any(|candidate| subtype(right_kind, *candidate) == TypeInclusion::Included)
                {
                    left_types.push(right_kind);
                }
                Resolution::Union(left_types)
            }
            (Resolution::Union(mut left_types), Resolution::Union(right_types)) => {
                for candidate in right_types {
                    if !left_types
                        .iter()
                        .any(|known| subtype(candidate, *known) == TypeInclusion::Included)
                    {
                        left_types.push(candidate);
                    }
                }
                Resolution::Union(left_types)
            }
        }
    }

    fn binary(&self, op: Node, left: &Resolution, right: &Resolution) -> Resolution {
        if op == Node::Mod {
            match left {
                Resolution::Atom(BasicType::String) => return Resolution::Atom(BasicType::String),
                Resolution::Atom(BasicType::Bytes) => return Resolution::Atom(BasicType::Bytes),
                Resolution::Atom(_)
                | Resolution::Union(_)
                | Resolution::Unknown
                | Resolution::TypeError => {}
            }
        }
        let (Resolution::Atom(left_kind), Resolution::Atom(right_kind)) = (left, right) else {
            return Resolution::Unknown;
        };
        let numeric_a = matches!(
            *left_kind,
            BasicType::Boolean | BasicType::Integer | BasicType::Float | BasicType::Complex
        );
        let numeric_b = matches!(
            *right_kind,
            BasicType::Boolean | BasicType::Integer | BasicType::Float | BasicType::Complex
        );
        let coerced = if *left_kind == BasicType::Complex || *right_kind == BasicType::Complex {
            BasicType::Complex
        } else if *left_kind == BasicType::Float || *right_kind == BasicType::Float {
            BasicType::Float
        } else {
            BasicType::Integer
        };
        if op == Node::Add {
            return match (*left_kind, *right_kind) {
                (BasicType::String, BasicType::String) => Resolution::Atom(BasicType::String),
                (BasicType::Bytes, BasicType::Bytes) => Resolution::Atom(BasicType::Bytes),
                (BasicType::List, BasicType::List) => Resolution::Atom(BasicType::List),
                (BasicType::Tuple, BasicType::Tuple) => Resolution::Atom(BasicType::Tuple),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::Sub {
            return match (*left_kind, *right_kind) {
                (BasicType::Set, BasicType::Set) => Resolution::Atom(BasicType::Set),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::Mod {
            return if numeric_a && numeric_b {
                Resolution::Atom(coerced)
            } else {
                Resolution::Unknown
            };
        }
        if op == Node::Mult {
            return match (*left_kind, *right_kind) {
                (BasicType::String, BasicType::Integer)
                | (BasicType::Integer, BasicType::String) => Resolution::Atom(BasicType::String),
                _ if numeric_a && numeric_b => Resolution::Atom(coerced),
                _ => Resolution::TypeError,
            };
        }
        if op == Node::FloorDiv || op == Node::Pow {
            return if numeric_a && numeric_b {
                Resolution::Atom(coerced)
            } else {
                Resolution::TypeError
            };
        }
        if op == Node::Div {
            return if numeric_a && numeric_b {
                Resolution::Atom(if coerced == BasicType::Integer {
                    BasicType::Float
                } else {
                    coerced
                })
            } else {
                Resolution::TypeError
            };
        }
        if matches!(
            op,
            Node::BitAnd | Node::BitOr | Node::BitXor | Node::LShift | Node::RShift
        ) {
            return if numeric_a && numeric_b && coerced == BasicType::Integer {
                Resolution::Atom(BasicType::Integer)
            } else {
                Resolution::TypeError
            };
        }
        Resolution::Unknown
    }
}

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionTypeWriter<I, N> {
    /// Worker recorder.
    pub(super) instruments: I,
    /// Syntax reader selected at composition.
    pub(super) nodes: N,
}

impl<I: ryo_language::Instruments, N: NodeServicePort> super::interface::ExpressionTypesServicePort
    for ExpressionTypeWriter<I, N>
{
    fn type_rows(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        id: ryo_language::Position,
        found: &Resolution,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    ) {
        if category_of(kind_of((file.table).kind_of(id))) != Category::Expression {
            return;
        }
        let mut write = |resolution: ryo_language::NameText<'static>,
                         kind: ryo_language::NameText<'static>| {
            rows.write(ryo_language::ExpressionTypeRow {
                id: self.nodes.node_cell(file, id),
                resolution: ModelNamesService.fixed_word(words, memo, resolution),
                type_: ModelNamesService.fixed_word(words, memo, kind),
                file: file.file,
                span: self.nodes.span_at(file, id),
            });
        };
        let name = crate::domain::expression_types::constants::name;
        let (label, none) = (
            ryo_language::NameText::from,
            ryo_language::NameText::from(super::constants::NO_TYPE),
        );
        match found {
            Resolution::Atom(kind) => write(label(super::constants::ATOM), name(*kind)),
            Resolution::Union(kinds) => {
                for kind in kinds {
                    write(label(super::constants::UNION), name(*kind));
                }
            }
            Resolution::Unknown => write(label(super::constants::UNKNOWN), none),
            Resolution::TypeError => write(label(super::constants::TYPE_ERROR), none),
        }
    }

    fn keyed_types(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: ryo_language::CellWord,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    ) {
        let Some(place) = self.nodes.keyed_place(file.file, file.tree, key) else {
            return;
        };
        if let Some(found) = types.get(usize::from(self.nodes.index_of(place))) {
            let id = self.nodes.table_id(file.tree.segments, place);
            self.type_rows(file, words, memo, id, found, rows);
        }
    }

    fn expression_type_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionTypeWriter.expression_type_rows)
            )));
        for (place, found) in types.iter().enumerate() {
            let place = ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX));
            let id = self.nodes.table_id(syntax.tree.segments, place);
            self.type_rows(syntax, words, memo, id, found, rows);
        }

        self.instruments.leave(mark, &[]);
    }
}
