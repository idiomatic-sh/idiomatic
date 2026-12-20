//! Read Rust bindings and stream their rows in syntax order.
use super::constants::NONE;
use super::constants::SELF_VALUE;
use super::interface::BindingsServicePort;
use super::types::Annotated;
use super::types::AssignedString;
use super::types::Binding;
use super::types::BindingSpread;
use super::types::Constness;
use super::types::LetPattern;
use super::types::Patternness;
use super::types::PossibleConstant;
use super::types::Preludeness;
use super::types::SingleBoundName;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::refinements::constants::POSITIONAL;
use crate::domain::refinements::constants::RECEIVER;
use crate::domain::refinements::constants::VARIADIC;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Rootness;
use crate::domain::tokens::types::Token;
use ryo_language::AnnotatesRow;
use ryo_language::AssignsRow;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::ParameterRow;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TableOrdinal;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

use ryo_language::Symbol;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
/// Rust bindings and their worker-bound policies.
#[derive(Clone)]
pub(super) struct BindingsService<I, V, E, C, A, S> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Syntax navigation selected by the worker.
    navigation: A,
    /// Lexical scopes and owners.
    scopes: S,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    A: NavigationServicePort,
    S: ScopesServicePort,
> BindingsService<I, V, E, C, A, S>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        navigation: A,
        scopes: S,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            navigation,
            scopes,
        }
    }
    /// Classify syntax that may bind a name.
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
    /// Recognize unqualified variants from the standard prelude.
    fn is_prelude_variant(&self, tree: &Tree<'_>, name: Position) -> Preludeness {
        let (from, to) = (
            usize::try_from(u32::from(self.navigation.start(tree, name))).unwrap_or(usize::MAX),
            usize::try_from(u32::from(self.navigation.end(tree, name))).unwrap_or(usize::MAX),
        );
        let source: &[u8] = tree.source.into();
        if source.get(from..to) == Some(NONE) {
            Preludeness::Prelude
        } else {
            Preludeness::NotPrelude
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: ElementReads,
    C: Cells,
    A: NavigationServicePort,
    S: ScopesServicePort,
> BindingsServicePort for BindingsService<I, V, E, C, A, S>
{
    fn bound_name(&self, tree: &Tree<'_>, owner: Position) -> SingleBoundName {
        let FoundPosition::Found(pattern) = self.navigation.first_body(tree, owner) else {
            return SingleBoundName::Unbound;
        };
        if self.navigation.kind(tree, pattern) != Kind::Node(Node::IdentPat) {
            return SingleBoundName::Unbound;
        }
        SingleBoundName::from(Option::from(self.navigation.child(
            tree,
            pattern,
            Kind::Node(Node::Name),
        )))
    }
    fn in_let_pattern(&self, tree: &Tree<'_>, at: Position) -> LetPattern {
        let mut up = at;
        while self.navigation.is_root(tree, up) == Rootness::Inner {
            up = self.navigation.parent(tree, up);
            let here = self.navigation.kind(tree, up);
            if here == Kind::Node(Node::LetStmt) {
                return if matches!(
                    self.navigation.first_body(tree, up),
                    FoundPosition::Found(whole) if whole != at
                ) {
                    LetPattern::In
                } else {
                    LetPattern::Outside
                };
            }
            if Self::is_pattern(here) == Patternness::NotPattern {
                return LetPattern::Outside;
            }
        }
        LetPattern::Outside
    }
    fn looks_like_constant(&self, tree: &Tree<'_>, name: Position) -> Constness {
        <&str>::from(NameText::from(SymbolText::from((
            tree.source,
            self.navigation.start(tree, name),
            self.navigation.end(tree, name),
        ))))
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
    fn assigned_string(&self, tree: &Tree<'_>, at: Position) -> AssignedString {
        AssignedString::from(
            Option::from(self.navigation.node_after(tree, at, Kind::Token(Token::Eq))).filter(
                |each| {
                    self.navigation.kind(tree, *each) == Kind::Node(Node::Literal)
                        && matches!(
                            self.navigation
                                .child(tree, *each, Kind::Token(Token::String)),
                            FoundPosition::Found(_)
                        )
                },
            ),
        )
    }
    fn names_a_possible_constant(&self, tree: &Tree<'_>, at: Position) -> PossibleConstant {
        if self.navigation.kind(tree, at) == Kind::Node(Node::IdentPat)
            && self.in_let_pattern(tree, at) == LetPattern::In
            && matches!(
                self.navigation.child(tree, at, Kind::Node(Node::Name)),
                FoundPosition::Found(name)
                    if self.looks_like_constant(tree, name) == Constness::Constant
                        && self.is_prelude_variant(tree, name) == Preludeness::NotPrelude
            )
        {
            PossibleConstant::Possible
        } else {
            PossibleConstant::Impossible
        }
    }
    fn parameters_of<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        list: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        ElementReads::children(&self.elements, tree.elements, list).filter(|each| {
            matches!(
                self.navigation.kind(tree, *each),
                Kind::Node(Node::SelfParam | Node::Param)
            )
        })
    }
    fn spread(&self, tree: &Tree<'_>, parameter: Position) -> BindingSpread {
        if matches!(
            self.navigation
                .child(tree, parameter, Kind::Token(Token::Dot3)),
            FoundPosition::Found(_)
        ) {
            BindingSpread::Rest
        } else {
            BindingSpread::One
        }
    }
    fn binding_of(&self, tree: &Tree<'_>, parameter: Position) -> Binding {
        match Option::from(self.bound_name(tree, parameter)).and_then(|name| {
            Option::from(self.navigation.name_text(tree, name)).map(|text| (name, text))
        }) {
            Some((id, name)) => Binding { id, name },
            None => Binding {
                id: parameter,
                name: Symbol::NO_SYMBOL,
            },
        }
    }
    fn annotations<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Annotated> + 'a {
        let element = self.navigation.kind(tree, at);
        let function = element == Kind::Node(Node::Fn)
            && matches!(
                self.navigation.child(tree, at, Kind::Node(Node::Name)),
                FoundPosition::Found(_)
            );
        let list = if function || element == Kind::Node(Node::ClosureExpr) {
            Option::from(self.navigation.child(tree, at, Kind::Node(Node::ParamList)))
        } else {
            None
        };
        let parameters = list.into_iter().flat_map(move |list| {
            ElementReads::children(&self.elements, tree.elements, list)
                .filter(move |each| self.navigation.kind(tree, *each) == Kind::Node(Node::Param))
                .filter_map(move |parameter| {
                    Some(Annotated {
                        owner: Option::from(self.bound_name(tree, parameter)).unwrap_or(parameter),
                        annotation: Option::from(self.navigation.node_after(
                            tree,
                            parameter,
                            Kind::Token(Token::Colon),
                        ))?,
                    })
                })
        });
        let returned = if function {
            Option::from(self.navigation.child(tree, at, Kind::Node(Node::RetType)))
                .and_then(|returned| Option::from(self.navigation.first_node(tree, returned)))
        } else {
            None
        }
        .map(move |annotation| Annotated {
            owner: at,
            annotation,
        });
        let declared = if element == Kind::Node(Node::LetStmt) {
            Option::from(self.bound_name(tree, at))
                .or_else(|| Option::from(self.navigation.first_body(tree, at)))
                .zip(Option::from(self.navigation.node_after(
                    tree,
                    at,
                    Kind::Token(Token::Colon),
                )))
        } else {
            None
        }
        .map(|(owner, annotation)| Annotated { owner, annotation });
        let item = if matches!(element, Kind::Node(Node::Const | Node::Static)) {
            Option::from(
                self.navigation
                    .node_after(tree, at, Kind::Token(Token::Colon)),
            )
        } else {
            None
        }
        .map(|annotation| Annotated {
            owner: at,
            annotation,
        });
        parameters.chain(returned).chain(declared).chain(item)
    }
    fn parameter_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ParameterRow> + 'a {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.parameter_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
            syntax_types::kind_bits(Kind::Node(Node::ClosureExpr)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                    return None;
                }
                if self.scopes.is_nameless_function(tree, at) != Namelessness::Named {
                    return None;
                }
                let FoundPosition::Found(list) =
                    self.navigation.child(tree, at, Kind::Node(Node::ParamList))
                else {
                    return None;
                };
                Some((at, list))
            })
            .flat_map(move |(at, list)| {
                self.parameters_of(tree, list)
                    .enumerate()
                    .map(move |item| (at, item))
            })
            .map(move |(at, (index, parameter))| {
                let ordinal = Integer::from(i64::from(TableOrdinal::from_index(index).0));
                if self.navigation.kind(tree, parameter) == Kind::Node(Node::SelfParam) {
                    let (param_kind, refinement_name) = RECEIVER;
                    let refinement =
                        self.navigation
                            .interned(tree, symbols, NameText::from(refinement_name));
                    let name = self
                        .navigation
                        .interned(tree, symbols, NameText::from(SELF_VALUE));
                    ParameterRow {
                        id: self.cells.node_id(tree.file, parameter),
                        kind: param_kind,
                        refinement: self.view.cell(refinement, symbols, tree.source, words),
                        name: self.view.cell(name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ByteSpan {
                            start: self.navigation.start(tree, parameter),
                            end: self.navigation.end(tree, parameter),
                        },
                    }
                } else {
                    let bound = self.binding_of(tree, parameter);
                    let (param_kind, refinement_name) = match self.spread(tree, parameter) {
                        BindingSpread::Rest => VARIADIC,
                        BindingSpread::One => POSITIONAL,
                    };
                    let refinement =
                        self.navigation
                            .interned(tree, symbols, NameText::from(refinement_name));
                    ParameterRow {
                        id: self.cells.node_id(tree.file, bound.id),
                        kind: param_kind,
                        refinement: self.view.cell(refinement, symbols, tree.source, words),
                        name: self.view.cell(bound.name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ByteSpan {
                            start: self.navigation.start(tree, parameter),
                            end: self.navigation.end(tree, parameter),
                        },
                    }
                }
            })
    }
    fn annotates_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = AnnotatesRow> + 'a {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.annotates_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
            syntax_types::kind_bits(Kind::Node(Node::ClosureExpr)),
            syntax_types::kind_bits(Kind::Node(Node::LetStmt)),
            syntax_types::kind_bits(Kind::Node(Node::Const)),
            syntax_types::kind_bits(Kind::Node(Node::Static)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |&at| {
                let _span = &span;
                wanted.contains(&self.elements.kind_at(tree.elements, at))
            })
            .flat_map(move |at| self.annotations(tree, at))
            .map(move |annotated| {
                let text = self.navigation.written(
                    tree,
                    symbols,
                    self.navigation.start(tree, annotated.annotation),
                    self.navigation.end(tree, annotated.annotation),
                );
                AnnotatesRow {
                    occurrence: self.cells.node_id(tree.file, annotated.annotation),
                    owner: self.cells.node_id(tree.file, annotated.owner),
                    annotation: self.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, annotated.annotation),
                        end: self.navigation.end(tree, annotated.annotation),
                    },
                }
            })
    }
    fn assigns_rows(&self, file: &mut FileParts<'_>) -> impl Iterator<Item = AssignsRow> {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingWriter.assigns_rows)
        )));
        let tree = &file.tree;
        let let_kind = syntax_types::kind_bits(Kind::Node(Node::LetStmt));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if self.elements.kind_at(tree.elements, at) != let_kind {
                    return None;
                }
                let SingleBoundName::Named(name) = self.bound_name(tree, at) else {
                    return None;
                };
                let AssignedString::Literal(literal) = self.assigned_string(tree, at) else {
                    return None;
                };
                Some(AssignsRow {
                    occurrence: self.cells.node_id(tree.file, literal),
                    binding: self.cells.node_id(tree.file, name),
                    value: self.cells.node_id(tree.file, literal),
                    owner: self.scopes.owner(tree, at),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, literal),
                        end: self.navigation.end(tree, literal),
                    },
                })
            })
    }
}
