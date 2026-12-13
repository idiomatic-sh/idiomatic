//! Read Rust bindings and stream their rows in syntax order.

use super::constants::NONE;
use super::constants::SELF_VALUE;
use super::interface::ReadBindings as _;
use super::types::{
    Annotated, Binding, BindingSpread, Constness, LetPattern, Patternness, PossibleConstant,
    Preludeness,
};
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::refinements::constants::{POSITIONAL, RECEIVER, VARIADIC};
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::kind_bits;

use crate::domain::syntax::types::{Kind, Rootness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    AnnotatesRow, AssignsRow, Dictionary, Integer, NameText, ParameterRow, Rows, Tree,
};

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

/// Read bindings with the worker selected at the provider root.
#[derive(Clone, Debug)]
pub(crate) struct BindingsService<V, I, E, S, C> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Element traversal.
    elements: E,
    /// Lexical ownership.
    scopes: S,
    /// Node identities.
    cells: C,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> BindingsService<V, I, E, S, C>
{
    /// Whether the name node at `name` is `None`, the one name of the prelude that a pattern writes with no path: it is the variant
    /// and not a binding.
    #[must_use = "discarding the returned value drops computed data"]
    fn is_prelude_variant(&self, tree: &Tree<'_>, name: ryo_language::Position) -> Preludeness {
        let syntax = self.reader.syntax();
        let (from, to) = (
            usize::try_from(u32::from(syntax.start(tree, name))).unwrap_or(usize::MAX),
            usize::try_from(u32::from(syntax.end(tree, name))).unwrap_or(usize::MAX),
        );
        let source: &[u8] = tree.source.into();
        if source.get(from..to) == Some(NONE) {
            Preludeness::Prelude
        } else {
            Preludeness::NotPrelude
        }
    }
    /// Bind grammar and instrumentation once for this worker.
    #[must_use = "retain the selected reader"]
    pub(crate) const fn new(reader: V, instruments: I, elements: E, scopes: S, cells: C) -> Self {
        Self {
            reader,
            instruments,
            elements,
            scopes,
            cells,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> super::interface::ReadBindings for BindingsService<V, I, E, S, C>
{
    fn bound_name(
        &self,
        tree: &Tree<'_>,
        owner: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        let syntax = self.reader.syntax();
        let pattern = syntax.first_body(tree, owner)?;
        if syntax.kind(tree, pattern) != Kind::Node(Node::IdentPat) {
            return None;
        }
        syntax.child(tree, pattern, Kind::Node(Node::Name))
    }

    fn in_let_pattern(&self, tree: &Tree<'_>, at: ryo_language::Position) -> LetPattern {
        let syntax = self.reader.syntax();
        let mut up = at;
        while syntax.is_root(tree, up) == Rootness::Inner {
            up = syntax.parent(tree, up);
            let here = syntax.kind(tree, up);
            if here == Kind::Node(Node::LetStmt) {
                return if syntax.first_body(tree, up).is_some_and(|whole| whole != at) {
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

    fn looks_like_constant(&self, tree: &Tree<'_>, name: ryo_language::Position) -> Constness {
        let syntax = self.reader.syntax();
        <&str>::from(
            tree.source
                .row_text(syntax.start(tree, name), syntax.end(tree, name)),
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

    fn assigned_string(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        let syntax = self.reader.syntax();
        syntax
            .node_after(tree, at, Kind::Token(Token::Eq))
            .filter(|each| {
                syntax.kind(tree, *each) == Kind::Node(Node::Literal)
                    && syntax
                        .child(tree, *each, Kind::Token(Token::String))
                        .is_some()
            })
    }

    fn names_a_possible_constant(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> PossibleConstant {
        let syntax = self.reader.syntax();
        if syntax.kind(tree, at) == Kind::Node(Node::IdentPat)
            && self.in_let_pattern(tree, at) == LetPattern::In
            && syntax
                .child(tree, at, Kind::Node(Node::Name))
                .is_some_and(|name| {
                    self.looks_like_constant(tree, name) == Constness::Constant
                        && self.is_prelude_variant(tree, name) == Preludeness::NotPrelude
                })
        {
            PossibleConstant::Possible
        } else {
            PossibleConstant::Impossible
        }
    }

    fn parameters_of<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        list: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a {
        self.elements.children(tree.elements, list).filter(|each| {
            matches!(
                self.reader.syntax().kind(tree, *each),
                Kind::Node(Node::SelfParam | Node::Param)
            )
        })
    }

    fn spread(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> BindingSpread {
        if self
            .reader
            .syntax()
            .child(tree, parameter, Kind::Token(Token::Dot3))
            .is_some()
        {
            BindingSpread::Rest
        } else {
            BindingSpread::One
        }
    }

    fn binding_of(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> Binding {
        match self.bound_name(tree, parameter).and_then(|name| {
            self.reader
                .syntax()
                .name_text(tree, name)
                .map(|text| (name, text))
        }) {
            Some((id, name)) => Binding { id, name },
            None => Binding {
                id: parameter,
                name: ryo_language::NO_SYMBOL,
            },
        }
    }

    fn annotations<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = Annotated> + 'a {
        let syntax = self.reader.syntax();
        let element = syntax.kind(tree, at);
        let function = element == Kind::Node(Node::Fn)
            && syntax.child(tree, at, Kind::Node(Node::Name)).is_some();
        let list = if function || element == Kind::Node(Node::ClosureExpr) {
            syntax.child(tree, at, Kind::Node(Node::ParamList))
        } else {
            None
        };
        let parameters = list.into_iter().flat_map(move |list| {
            self.elements
                .children(tree.elements, list)
                .filter(move |each| syntax.kind(tree, *each) == Kind::Node(Node::Param))
                .filter_map(move |parameter| {
                    Some(Annotated {
                        owner: self.bound_name(tree, parameter).unwrap_or(parameter),
                        annotation: syntax.node_after(
                            tree,
                            parameter,
                            Kind::Token(Token::Colon),
                        )?,
                    })
                })
        });
        let returned = if function {
            syntax
                .child(tree, at, Kind::Node(Node::RetType))
                .and_then(|returned| syntax.first_node(tree, returned))
        } else {
            None
        }
        .map(move |annotation| Annotated {
            owner: at,
            annotation,
        });
        let declared = if element == Kind::Node(Node::LetStmt) {
            self.bound_name(tree, at)
                .or_else(|| syntax.first_body(tree, at))
                .zip(syntax.node_after(tree, at, Kind::Token(Token::Colon)))
        } else {
            None
        }
        .map(|(owner, annotation)| Annotated { owner, annotation });
        let item = if matches!(element, Kind::Node(Node::Const | Node::Static)) {
            syntax.node_after(tree, at, Kind::Token(Token::Colon))
        } else {
            None
        }
        .map(|annotation| Annotated {
            owner: at,
            annotation,
        });
        parameters.chain(returned).chain(declared).chain(item)
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    E: ryo_language::ElementReads,
    S: crate::domain::scopes::interface::ReadScopes,
    C: ryo_language::Cells,
> super::interface::Bindings for BindingsService<V, I, E, S, C>
{
    fn parameter_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ParameterRow>,
    ) {
        let syntax = self.reader.syntax();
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
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            if self.scopes.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let Some(list) = syntax.child(&tree, at, Kind::Node(Node::ParamList)) else {
                continue;
            };
            for (index, parameter) in self.parameters_of(&tree, list).enumerate() {
                let ordinal = Integer::from(i64::from(u32::try_from(index).unwrap_or(u32::MAX)));
                if syntax.kind(&tree, parameter) == Kind::Node(Node::SelfParam) {
                    let (param_kind, refinement_name) = RECEIVER;
                    let refinement =
                        syntax.interned(&tree, symbols, NameText::from(refinement_name));
                    let name = syntax.interned(&tree, symbols, NameText::from(SELF_VALUE));
                    rows.write(ParameterRow {
                        id: self.cells.node_id(tree.file, parameter),
                        kind: param_kind,
                        refinement: self.reader.cell(refinement, symbols, tree.source, words),
                        name: self.reader.cell(name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: syntax.start(&tree, parameter),
                            end: syntax.end(&tree, parameter),
                        },
                    });
                } else {
                    let bound = self.binding_of(&tree, parameter);
                    let (param_kind, refinement_name) = match self.spread(&tree, parameter) {
                        BindingSpread::Rest => VARIADIC,
                        BindingSpread::One => POSITIONAL,
                    };
                    let refinement =
                        syntax.interned(&tree, symbols, NameText::from(refinement_name));
                    rows.write(ParameterRow {
                        id: self.cells.node_id(tree.file, bound.id),
                        kind: param_kind,
                        refinement: self.reader.cell(refinement, symbols, tree.source, words),
                        name: self.reader.cell(bound.name, symbols, tree.source, words),
                        ordinal,
                        owner: self.cells.node_id(tree.file, at),
                        file: tree.file,
                        span: ryo_language::ByteSpan {
                            start: syntax.start(&tree, parameter),
                            end: syntax.end(&tree, parameter),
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
        let syntax = self.reader.syntax();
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
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            for annotated in self.annotations(&tree, at) {
                let text = syntax.written(
                    &tree,
                    symbols,
                    syntax.start(&tree, annotated.annotation),
                    syntax.end(&tree, annotated.annotation),
                );
                rows.write(AnnotatesRow {
                    occurrence: self.cells.node_id(tree.file, annotated.annotation),
                    owner: self.cells.node_id(tree.file, annotated.owner),
                    annotation: self.reader.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ryo_language::ByteSpan {
                        start: syntax.start(&tree, annotated.annotation),
                        end: syntax.end(&tree, annotated.annotation),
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
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BindingWriter.assigns_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let let_kind = kind_bits(Kind::Node(Node::LetStmt));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != let_kind {
                continue;
            }
            let Some(name) = self.bound_name(&tree, at) else {
                continue;
            };
            let Some(literal) = self.assigned_string(&tree, at) else {
                continue;
            };
            rows.write(AssignsRow {
                occurrence: self.cells.node_id(tree.file, literal),
                binding: self.cells.node_id(tree.file, name),
                value: self.cells.node_id(tree.file, literal),
                owner: self
                    .reader
                    .cell(self.scopes.owner(&tree, at), symbols, tree.source, words),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: syntax.start(&tree, literal),
                    end: syntax.end(&tree, literal),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
