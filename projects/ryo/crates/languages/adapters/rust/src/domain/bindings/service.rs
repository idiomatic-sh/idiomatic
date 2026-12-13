//! Read Rust bindings and stream their rows in syntax order.

use super::constants::NONE;
use super::constants::SELF_VALUE;
use super::interface::Bindings;
use super::types::BindingWriter;
use super::types::{
    Annotated, Binding, BindingSpread, Constness, LetPattern, Patternness, PossibleConstant,
    Preludeness,
};
use crate::domain::file_view::interface::ReadFile as _;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::refinements::constants::{POSITIONAL, RECEIVER, VARIADIC};
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::{
    child, end, first_body, first_node, interned, is_root, kind, kind_bits, name_text, node_after,
    parent, start, written,
};
use crate::domain::syntax::types::{Kind, Rootness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    AnnotatesRow, AssignsRow, Cells as _, Dictionary, ElementReads as _, Integer, NameText,
    ParameterRow, Rows, Tree,
};

/// The `NAME` node a `let` or a parameter at `owner` binds: its pattern is one name, and not a
/// destructuring or a wildcard.
#[must_use = "discarding the returned value drops computed data"]
fn bound_name(tree: &Tree<'_>, owner: ryo_language::Position) -> Option<ryo_language::Position> {
    let pattern = first_body(tree, owner)?;
    if kind(tree, pattern) != Kind::Node(Node::IdentPat) {
        return None;
    }
    child(tree, pattern, Kind::Node(Node::Name))
}

/// Whether a kind of node is a pattern, or a part of one.
fn is_pattern(kind: Kind) -> Patternness {
    if matches!(
        kind,
        Kind::Node(
            Node::BoxPat
                | Node::ConstBlockPat
                | Node::DerefPat
                | Node::IdentPat
                | Node::LiteralPat
                | Node::MacroPat
                | Node::OrPat
                | Node::ParenPat
                | Node::PathPat
                | Node::RangePat
                | Node::RecordPat
                | Node::RecordPatField
                | Node::RecordPatFieldList
                | Node::RefPat
                | Node::RestPat
                | Node::SlicePat
                | Node::TuplePat
                | Node::TupleStructPat
                | Node::WildcardPat
        )
    ) {
        Patternness::Pattern
    } else {
        Patternness::NotPattern
    }
}

/// Whether the name pattern at `at` is nested in the pattern of a `let`, and not the whole pattern: it binds one of the names a
/// destructuring `let` binds.
#[must_use = "discarding the returned value drops computed data"]
fn in_let_pattern(tree: &Tree<'_>, at: ryo_language::Position) -> LetPattern {
    let mut up = at;
    while is_root(tree, up) == Rootness::Inner {
        up = parent(tree, up);
        let here = kind(tree, up);
        if here == Kind::Node(Node::LetStmt) {
            return if first_body(tree, up).is_some_and(|whole| whole != at) {
                LetPattern::In
            } else {
                LetPattern::Outside
            };
        }
        if is_pattern(here) == Patternness::NotPattern {
            return LetPattern::Outside;
        }
    }
    LetPattern::Outside
}

/// Whether the name node at `name` starts as a constant, a unit struct or a variant is written: such a name in a pattern may be one
/// of those and not a binding, which the syntax alone does not say.
#[must_use = "discarding the returned value drops computed data"]
fn looks_like_constant(tree: &Tree<'_>, name: ryo_language::Position) -> Constness {
    <&str>::from(tree.source.row_text(start(tree, name), end(tree, name)))
        .chars()
        .next()
        .map_or(Constness::NotConstant, |first| {
            if first.is_uppercase() {
                Constness::Constant
            } else {
                Constness::NotConstant
            }
        })
}

/// Whether the name node at `name` is `None`, the one name of the prelude that a pattern writes with no path: it is the variant
/// and not a binding.
#[must_use = "discarding the returned value drops computed data"]
fn is_prelude_variant(tree: &Tree<'_>, name: ryo_language::Position) -> Preludeness {
    let (from, to) = (
        usize::try_from(u32::from(start(tree, name))).unwrap_or(usize::MAX),
        usize::try_from(u32::from(end(tree, name))).unwrap_or(usize::MAX),
    );
    let source: &[u8] = tree.source.into();
    if source.get(from..to) == Some(NONE) {
        Preludeness::Prelude
    } else {
        Preludeness::NotPrelude
    }
}

/// The value a single-name `let` at `at` binds, when it is a string literal.
#[must_use = "discarding the returned value drops computed data"]
fn assigned_string(tree: &Tree<'_>, at: ryo_language::Position) -> Option<ryo_language::Position> {
    node_after(tree, at, Kind::Token(Token::Eq)).filter(|each| {
        kind(tree, *each) == Kind::Node(Node::Literal)
            && child(tree, *each, Kind::Token(Token::String)).is_some()
    })
}

/// Whether the element at `at` is a name in a destructuring `let` that starts as a constant does: it may be one, and then it binds
/// nothing.
#[must_use = "discarding the returned value drops computed data"]
fn names_a_possible_constant(tree: &Tree<'_>, at: ryo_language::Position) -> PossibleConstant {
    if kind(tree, at) == Kind::Node(Node::IdentPat)
        && in_let_pattern(tree, at) == LetPattern::In
        && child(tree, at, Kind::Node(Node::Name)).is_some_and(|name| {
            looks_like_constant(tree, name) == Constness::Constant
                && is_prelude_variant(tree, name) == Preludeness::NotPrelude
        })
    {
        PossibleConstant::Possible
    } else {
        PossibleConstant::Impossible
    }
}

/// The receiver and the parameters of the parameter list at `list`, in order.
fn parameters_of<'a>(
    tree: &'a Tree<'a>,
    list: ryo_language::Position,
) -> impl Iterator<Item = ryo_language::Position> + 'a {
    ryo_language::ElementReads::children(&ryo_language::ElementReadsService, tree.elements, list)
        .filter(|each| matches!(kind(tree, *each), Kind::Node(Node::SelfParam | Node::Param)))
}

/// How many arguments the parameter at `parameter` takes: the arguments left over when it is written `...` (the Rust Reference,
/// "External blocks": variadic functions), else one.
#[must_use = "discarding the returned value drops computed data"]
fn spread(tree: &Tree<'_>, parameter: ryo_language::Position) -> BindingSpread {
    if child(tree, parameter, Kind::Token(Token::Dot3)).is_some() {
        BindingSpread::Rest
    } else {
        BindingSpread::One
    }
}

/// What the parameter at `parameter` binds: its name when its pattern is one name, and with it the name's element; otherwise the
/// parameter, which has no name (a destructuring pattern, a wildcard, no pattern at all).
#[must_use = "discarding the returned value drops computed data"]
fn binding_of(tree: &Tree<'_>, parameter: ryo_language::Position) -> Binding {
    match bound_name(tree, parameter)
        .and_then(|name| name_text(tree, name).map(|text| (name, text)))
    {
        Some((id, name)) => Binding { id, name },
        None => Binding {
            id: parameter,
            name: ryo_language::NO_SYMBOL,
        },
    }
}

/// The types the element at `at` annotates, each with what it annotates: the parameters a name or a pattern binds and the result of a
/// function, a closure's parameters, the pattern of a `let`, and a `const` or a `static` item, which its own node is known by.
fn annotations<'a>(
    tree: &'a Tree<'a>,
    at: ryo_language::Position,
) -> impl Iterator<Item = Annotated> + 'a {
    let element = kind(tree, at);
    let function =
        element == Kind::Node(Node::Fn) && child(tree, at, Kind::Node(Node::Name)).is_some();
    let list = if function || element == Kind::Node(Node::ClosureExpr) {
        child(tree, at, Kind::Node(Node::ParamList))
    } else {
        None
    };
    let parameters = list.into_iter().flat_map(move |list| {
        ryo_language::ElementReads::children(
            &ryo_language::ElementReadsService,
            tree.elements,
            list,
        )
        .filter(move |each| kind(tree, *each) == Kind::Node(Node::Param))
        .filter_map(move |parameter| {
            Some(Annotated {
                owner: bound_name(tree, parameter).unwrap_or(parameter),
                annotation: node_after(tree, parameter, Kind::Token(Token::Colon))?,
            })
        })
    });
    let returned = if function {
        child(tree, at, Kind::Node(Node::RetType)).and_then(|returned| first_node(tree, returned))
    } else {
        None
    }
    .map(move |annotation| Annotated {
        owner: at,
        annotation,
    });
    let declared = if element == Kind::Node(Node::LetStmt) {
        bound_name(tree, at)
            .or_else(|| first_body(tree, at))
            .zip(node_after(tree, at, Kind::Token(Token::Colon)))
    } else {
        None
    }
    .map(|(owner, annotation)| Annotated { owner, annotation });
    let item = if matches!(element, Kind::Node(Node::Const | Node::Static)) {
        node_after(tree, at, Kind::Token(Token::Colon))
    } else {
        None
    }
    .map(|annotation| Annotated {
        owner: at,
        annotation,
    });
    parameters.chain(returned).chain(declared).chain(item)
}

/// Stateless service implementing `Bindings`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BindingsService;

impl Bindings for BindingsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = BindingWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        BindingWriter { instruments }
    }

    fn bound_name(
        &self,
        tree: &Tree<'_>,
        owner: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        bound_name(tree, owner)
    }

    fn in_let_pattern(&self, tree: &Tree<'_>, at: ryo_language::Position) -> LetPattern {
        in_let_pattern(tree, at)
    }

    fn looks_like_constant(&self, tree: &Tree<'_>, name: ryo_language::Position) -> Constness {
        looks_like_constant(tree, name)
    }

    fn assigned_string(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        assigned_string(tree, at)
    }

    fn names_a_possible_constant(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> PossibleConstant {
        names_a_possible_constant(tree, at)
    }

    fn parameters_of<'a>(
        &self,
        tree: &'a Tree<'a>,
        list: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        parameters_of(tree, list)
    }

    fn spread(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> BindingSpread {
        spread(tree, parameter)
    }

    fn binding_of(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> Binding {
        binding_of(tree, parameter)
    }

    fn annotations<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = Annotated> + 'a {
        annotations(tree, at)
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteBindings for BindingWriter<'_, I> {
    fn parameter_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ParameterRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.parameter_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Fn)),
            kind_bits(Kind::Node(Node::ClosureExpr)),
        ];
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            if ScopesService.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let Some(list) = child(&tree, at, Kind::Node(Node::ParamList)) else {
                continue;
            };
            for (index, parameter) in BindingsService.parameters_of(&tree, list).enumerate() {
                let ordinal = Integer::from(i64::from(u32::try_from(index).unwrap_or(u32::MAX)));
                if kind(&tree, parameter) == Kind::Node(Node::SelfParam) {
                    let (param_kind, refinement_name) = RECEIVER;
                    let refinement = interned(&tree, symbols, NameText::from(refinement_name));
                    let name = interned(&tree, symbols, NameText::from(SELF_VALUE));
                    rows.write(ParameterRow {
                        id: ryo_language::CellsService.node_id(tree.file, parameter),
                        kind: param_kind,
                        refinement: ryo_language::ElementReadsService.cell(
                            refinement,
                            symbols,
                            tree.source,
                            words,
                        ),
                        name: ryo_language::ElementReadsService.cell(
                            name,
                            symbols,
                            tree.source,
                            words,
                        ),
                        ordinal,
                        owner: ryo_language::CellsService.node_id(tree.file, at),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: start(&tree, parameter),
                            end: end(&tree, parameter),
                        },
                    });
                } else {
                    let bound = BindingsService.binding_of(&tree, parameter);
                    let (param_kind, refinement_name) =
                        match BindingsService.spread(&tree, parameter) {
                            BindingSpread::Rest => VARIADIC,
                            BindingSpread::One => POSITIONAL,
                        };
                    let refinement = interned(&tree, symbols, NameText::from(refinement_name));
                    rows.write(ParameterRow {
                        id: ryo_language::CellsService.node_id(tree.file, bound.id),
                        kind: param_kind,
                        refinement: ryo_language::ElementReadsService.cell(
                            refinement,
                            symbols,
                            tree.source,
                            words,
                        ),
                        name: ryo_language::ElementReadsService.cell(
                            bound.name,
                            symbols,
                            tree.source,
                            words,
                        ),
                        ordinal,
                        owner: ryo_language::CellsService.node_id(tree.file, at),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: start(&tree, parameter),
                            end: end(&tree, parameter),
                        },
                    });
                }
            }
        }
        self.instruments.leave(start_point, &[]);
    }
    fn annotates_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<AnnotatesRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.annotates_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::Fn)),
            kind_bits(Kind::Node(Node::ClosureExpr)),
            kind_bits(Kind::Node(Node::LetStmt)),
            kind_bits(Kind::Node(Node::Const)),
            kind_bits(Kind::Node(Node::Static)),
        ];
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            for annotated in BindingsService.annotations(&tree, at) {
                let text = written(
                    &tree,
                    symbols,
                    start(&tree, annotated.annotation),
                    end(&tree, annotated.annotation),
                );
                rows.write(AnnotatesRow {
                    occurrence: ryo_language::CellsService.node_id(tree.file, annotated.annotation),
                    owner: ryo_language::CellsService.node_id(tree.file, annotated.owner),
                    annotation: ryo_language::ElementReadsService.cell(
                        text,
                        symbols,
                        tree.source,
                        words,
                    ),
                    file: tree.file,
                    span: ryo_language::ByteSpan {
                        start: start(&tree, annotated.annotation),
                        end: end(&tree, annotated.annotation),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }
    fn assigns_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<AssignsRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.assigns_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let let_kind = kind_bits(Kind::Node(Node::LetStmt));
        for at in ryo_language::ElementReadsService.visited(tree.elements, VisitScope::OwnOnly) {
            if ryo_language::ElementReadsService.kind_at(tree.elements, at) != let_kind {
                continue;
            }
            let Some(name) = BindingsService.bound_name(&tree, at) else {
                continue;
            };
            let Some(literal) = BindingsService.assigned_string(&tree, at) else {
                continue;
            };
            rows.write(AssignsRow {
                occurrence: ryo_language::CellsService.node_id(tree.file, literal),
                binding: ryo_language::CellsService.node_id(tree.file, name),
                value: ryo_language::CellsService.node_id(tree.file, literal),
                owner: ryo_language::ElementReadsService.cell(
                    ScopesService.owner(&tree, at),
                    symbols,
                    tree.source,
                    words,
                ),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: start(&tree, literal),
                    end: end(&tree, literal),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
