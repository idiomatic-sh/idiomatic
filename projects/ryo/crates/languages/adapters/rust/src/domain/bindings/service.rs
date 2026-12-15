//! Read Rust bindings and stream their rows in syntax order.
use super::constants::{NONE, SELF_VALUE};
use super::interface::{Bindings, WriteBindings};
use super::types::{
    Annotated, Binding, BindingSpread, Constness, LetPattern, Patternness, PossibleConstant,
    Preludeness,
};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::refinements::constants::{POSITIONAL, RECEIVER, VARIADIC};
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::types::{Kind, Rootness};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use crate::domain::tokens::types::Token;
use ryo_language::{
    AnnotatesRow, AssignsRow, ByteSpan, Cells, Dictionary, ElementReads, ElementReadsService,
    Instruments, Integer, NameText, ParameterRow, PointName, Position, Rows, Symbol, Tree,
};

/// The `NAME` node a `let` or a parameter at `owner` binds: its pattern is one name, and not a
/// destructuring or a wildcard.
#[must_use = "discarding the returned value drops computed data"]
fn bound_name(tree: &Tree<'_>, owner: Position) -> Option<Position> {
    let pattern = syntax::first_body(tree, owner)?;
    if syntax::kind(tree, pattern) != Kind::Node(Node::IdentPat) {
        return None;
    }
    syntax::child(tree, pattern, Kind::Node(Node::Name))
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
fn in_let_pattern(tree: &Tree<'_>, at: Position) -> LetPattern {
    let mut up = at;
    while syntax::is_root(tree, up) == Rootness::Inner {
        up = syntax::parent(tree, up);
        let here = syntax::kind(tree, up);
        if here == Kind::Node(Node::LetStmt) {
            return if syntax::first_body(tree, up).is_some_and(|whole| whole != at) {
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
fn looks_like_constant(tree: &Tree<'_>, name: Position) -> Constness {
    <&str>::from(
        tree.source
            .row_text(syntax::start(tree, name), syntax::end(tree, name)),
    )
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
fn is_prelude_variant(tree: &Tree<'_>, name: Position) -> Preludeness {
    let (from, to) = (
        usize::try_from(u32::from(syntax::start(tree, name))).unwrap_or(usize::MAX),
        usize::try_from(u32::from(syntax::end(tree, name))).unwrap_or(usize::MAX),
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
fn assigned_string(tree: &Tree<'_>, at: Position) -> Option<Position> {
    syntax::node_after(tree, at, Kind::Token(Token::Eq)).filter(|each| {
        syntax::kind(tree, *each) == Kind::Node(Node::Literal)
            && syntax::child(tree, *each, Kind::Token(Token::String)).is_some()
    })
}

/// Whether the element at `at` is a name in a destructuring `let` that starts as a constant does: it may be one, and then it binds
/// nothing.
#[must_use = "discarding the returned value drops computed data"]
fn names_a_possible_constant(tree: &Tree<'_>, at: Position) -> PossibleConstant {
    if syntax::kind(tree, at) == Kind::Node(Node::IdentPat)
        && in_let_pattern(tree, at) == LetPattern::In
        && syntax::child(tree, at, Kind::Node(Node::Name)).is_some_and(|name| {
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
fn parameters_of<'a>(tree: &'a Tree<'a>, list: Position) -> impl Iterator<Item = Position> + 'a {
    ElementReads::children(&ElementReadsService, tree.elements, list).filter(|each| {
        matches!(
            syntax::kind(tree, *each),
            Kind::Node(Node::SelfParam | Node::Param)
        )
    })
}

/// How many arguments the parameter at `parameter` takes: the arguments left over when it is written `...` (the Rust Reference,
/// "External blocks": variadic functions), else one.
#[must_use = "discarding the returned value drops computed data"]
fn spread(tree: &Tree<'_>, parameter: Position) -> BindingSpread {
    if syntax::child(tree, parameter, Kind::Token(Token::Dot3)).is_some() {
        BindingSpread::Rest
    } else {
        BindingSpread::One
    }
}

/// What the parameter at `parameter` binds: its name when its pattern is one name, and with it the name's element; otherwise the
/// parameter, which has no name (a destructuring pattern, a wildcard, no pattern at all).
#[must_use = "discarding the returned value drops computed data"]
fn binding_of(tree: &Tree<'_>, parameter: Position) -> Binding {
    match bound_name(tree, parameter)
        .and_then(|name| syntax::name_text(tree, name).map(|text| (name, text)))
    {
        Some((id, name)) => Binding { id, name },
        None => Binding {
            id: parameter,
            name: Symbol::NO_SYMBOL,
        },
    }
}

/// The types the element at `at` annotates, each with what it annotates: the parameters a name or a pattern binds and the result of a
/// function, a closure's parameters, the pattern of a `let`, and a `const` or a `static` item, which its own node is known by.
fn annotations<'a>(tree: &'a Tree<'a>, at: Position) -> impl Iterator<Item = Annotated> + 'a {
    let element = syntax::kind(tree, at);
    let function = element == Kind::Node(Node::Fn)
        && syntax::child(tree, at, Kind::Node(Node::Name)).is_some();
    let list = if function || element == Kind::Node(Node::ClosureExpr) {
        syntax::child(tree, at, Kind::Node(Node::ParamList))
    } else {
        None
    };
    let parameters = list.into_iter().flat_map(move |list| {
        ElementReads::children(&ElementReadsService, tree.elements, list)
            .filter(move |each| syntax::kind(tree, *each) == Kind::Node(Node::Param))
            .filter_map(move |parameter| {
                Some(Annotated {
                    owner: bound_name(tree, parameter).unwrap_or(parameter),
                    annotation: syntax::node_after(tree, parameter, Kind::Token(Token::Colon))?,
                })
            })
    });
    let returned = if function {
        syntax::child(tree, at, Kind::Node(Node::RetType))
            .and_then(|returned| syntax::first_node(tree, returned))
    } else {
        None
    }
    .map(move |annotation| Annotated {
        owner: at,
        annotation,
    });
    let declared = if element == Kind::Node(Node::LetStmt) {
        bound_name(tree, at)
            .or_else(|| syntax::first_body(tree, at))
            .zip(syntax::node_after(tree, at, Kind::Token(Token::Colon)))
    } else {
        None
    }
    .map(|(owner, annotation)| Annotated { owner, annotation });
    let item = if matches!(element, Kind::Node(Node::Const | Node::Static)) {
        syntax::node_after(tree, at, Kind::Token(Token::Colon))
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
    fn bound_name(&self, tree: &Tree<'_>, owner: Position) -> Option<Position> {
        bound_name(tree, owner)
    }

    fn in_let_pattern(&self, tree: &Tree<'_>, at: Position) -> LetPattern {
        in_let_pattern(tree, at)
    }

    fn looks_like_constant(&self, tree: &Tree<'_>, name: Position) -> Constness {
        looks_like_constant(tree, name)
    }

    fn assigned_string(&self, tree: &Tree<'_>, at: Position) -> Option<Position> {
        assigned_string(tree, at)
    }

    fn names_a_possible_constant(&self, tree: &Tree<'_>, at: Position) -> PossibleConstant {
        names_a_possible_constant(tree, at)
    }

    fn parameters_of<'a>(
        &self,
        tree: &'a Tree<'a>,
        list: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        parameters_of(tree, list)
    }

    fn spread(&self, tree: &Tree<'_>, parameter: Position) -> BindingSpread {
        spread(tree, parameter)
    }

    fn binding_of(&self, tree: &Tree<'_>, parameter: Position) -> Binding {
        binding_of(tree, parameter)
    }

    fn annotations<'a>(
        &self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Annotated> + 'a {
        annotations(tree, at)
    }
}

/// Streams the requested rows using this worker's file view.
#[derive(Clone, Debug)]
pub(crate) struct BindingWriter<I, V, E, C, T, S> {
    /// The provider recorder.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read the syntax elements visited by the file view.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Interpret Rust syntax for this family of rows.
    syntax: T,
    /// Find the scope enclosing each row.
    scopes: S,
}

impl<I: Instruments, V, E, C, T, S> BindingWriter<I, V, E, C, T, S> {
    /// Bind the recorder and file view once per worker.
    pub(crate) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        syntax: T,
        scopes: S,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            syntax,
            scopes,
        }
    }
}

impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    T: Bindings,
    S: ScopesServicePort,
> WriteBindings for BindingWriter<I, V, E, C, T, S>
{
    fn parameter_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<ParameterRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.parameter_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
            syntax_types::kind_bits(Kind::Node(Node::ClosureExpr)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            if self.scopes.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let Some(list) = syntax::child(&tree, at, Kind::Node(Node::ParamList)) else {
                continue;
            };
            for (index, parameter) in self.syntax.parameters_of(&tree, list).enumerate() {
                let ordinal = Integer::from(i64::from(u32::try_from(index).unwrap_or(u32::MAX)));
                if syntax::kind(&tree, parameter) == Kind::Node(Node::SelfParam) {
                    let (param_kind, refinement_name) = RECEIVER;
                    let refinement =
                        syntax::interned(&tree, symbols, NameText::from(refinement_name));
                    let name = syntax::interned(&tree, symbols, NameText::from(SELF_VALUE));
                    rows.write(ParameterRow {
                        id: self.cells.node_id(tree.file, parameter),
                        kind: param_kind,
                        refinement: self.view.cell(refinement, symbols, tree.source, words),
                        name: self.view.cell(name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ByteSpan {
                            start: syntax::start(&tree, parameter),
                            end: syntax::end(&tree, parameter),
                        },
                    });
                } else {
                    let bound = self.syntax.binding_of(&tree, parameter);
                    let (param_kind, refinement_name) = match self.syntax.spread(&tree, parameter) {
                        BindingSpread::Rest => VARIADIC,
                        BindingSpread::One => POSITIONAL,
                    };
                    let refinement =
                        syntax::interned(&tree, symbols, NameText::from(refinement_name));
                    rows.write(ParameterRow {
                        id: self.cells.node_id(tree.file, bound.id),
                        kind: param_kind,
                        refinement: self.view.cell(refinement, symbols, tree.source, words),
                        name: self.view.cell(bound.name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ByteSpan {
                            start: syntax::start(&tree, parameter),
                            end: syntax::end(&tree, parameter),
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
        words: &mut Dictionary,
        rows: &mut impl Rows<AnnotatesRow>,
    ) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.annotates_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
            syntax_types::kind_bits(Kind::Node(Node::ClosureExpr)),
            syntax_types::kind_bits(Kind::Node(Node::LetStmt)),
            syntax_types::kind_bits(Kind::Node(Node::Const)),
            syntax_types::kind_bits(Kind::Node(Node::Static)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            for annotated in self.syntax.annotations(&tree, at) {
                let text = syntax::written(
                    &tree,
                    symbols,
                    syntax::start(&tree, annotated.annotation),
                    syntax::end(&tree, annotated.annotation),
                );
                rows.write(AnnotatesRow {
                    occurrence: self.cells.node_id(tree.file, annotated.annotation),
                    owner: self.cells.node_id(tree.file, annotated.owner),
                    annotation: self.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax::start(&tree, annotated.annotation),
                        end: syntax::end(&tree, annotated.annotation),
                    },
                });
            }
        }
        self.instruments.leave(start_point, &[]);
    }
    fn assigns_rows(&self, file: FileParts<'_>, rows: &mut impl Rows<AssignsRow>) {
        let start_point = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.assigns_rows)
        )));
        let FileParts { tree, .. } = file;
        let let_kind = syntax_types::kind_bits(Kind::Node(Node::LetStmt));
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if self.elements.kind_at(tree.elements, at) != let_kind {
                continue;
            }
            let Some(name) = self.syntax.bound_name(&tree, at) else {
                continue;
            };
            let Some(literal) = self.syntax.assigned_string(&tree, at) else {
                continue;
            };
            rows.write(AssignsRow {
                occurrence: self.cells.node_id(tree.file, literal),
                binding: self.cells.node_id(tree.file, name),
                value: self.cells.node_id(tree.file, literal),
                owner: self.scopes.owner(&tree, at),
                file: tree.file,
                span: ByteSpan {
                    start: syntax::start(&tree, literal),
                    end: syntax::end(&tree, literal),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
