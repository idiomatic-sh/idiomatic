//! Implementation of `Specs`.

use super::interface::Specs;
use super::types::{Declares, Underlying};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{before, kind, nodes, parent, token, tokens};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;
use ryo_language::{Cells as _, CellsService, Count, NodeId, Position, Symbol};

/// Stateless service implementing `Specs`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpecsService;

/// How many names the `ValueSpec` at `spec` declares: one more than the commas before its `=`.
fn name_count(tree: &WalkedTree<'_, impl ryo_language::Instruments>, spec: Position) -> Count {
    Count::from(
        1 + tokens(tree, spec)
            .take_while(|each| each.token != Token::Assign)
            .filter(|each| each.token == Token::Comma)
            .count(),
    )
}

impl Specs for SpecsService {
    fn declares(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Declares> {
        tokens(tree, parent(tree, spec)).find_map(|each| {
            if each.token == Token::Const {
                Some(Declares::Constants)
            } else if each.token == Token::Var {
                Some(Declares::Variables)
            } else if each.token == Token::Type {
                Some(Declares::Types)
            } else if each.token == Token::Import {
                Some(Declares::Imports)
            } else {
                None
            }
        })
    }

    fn names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        nodes(tree, spec).take(usize::from(name_count(tree, spec)))
    }

    fn value_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let given = nodes(tree, spec).nth(usize::from(name_count(tree, spec)))?;
        match token(tree, spec, Token::Assign) {
            Some(assign) if before(tree, assign, given) == SiblingOrder::Before => None,
            Some(_) | None => Some(given),
        }
    }

    fn declared_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec).last()
    }

    fn underlying(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Underlying {
        if token(tree, spec, Token::Assign).is_some() {
            return Underlying::Alias;
        }
        match self.declared_type(tree, spec).map(|each| kind(tree, each)) {
            Some(Kind::Node(Node::StructType)) => Underlying::Structure,
            Some(Kind::Node(Node::InterfaceType)) => Underlying::Interface,
            Some(Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) | None => Underlying::Other,
        }
    }

    fn name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec)
            .next()
            .filter(|each| kind(tree, *each) == Kind::Node(Node::Ident))
    }

    fn import_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let mut each = nodes(tree, spec);
        let first = each.next()?;
        (each.next().is_some() && kind(tree, first) == Kind::Node(Node::Ident)).then_some(first)
    }

    fn import_path(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        nodes(tree, spec).find(|each| kind(tree, *each) == Kind::Node(Node::BasicLit))
    }

    fn written_as_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Option<Position> {
        let above = parent(tree, ident);
        let mut siblings = nodes(tree, above);
        let first = siblings.next();
        let last = nodes(tree, above).last();
        let typed = match kind(tree, above) {
            Kind::Node(
                Node::StarExpr | Node::MapType | Node::ChanType | Node::Ellipsis | Node::ArrayType,
            ) => Some(ident),
            Kind::Node(Node::IndexExpr | Node::IndexListExpr | Node::CompositeLit) => first,
            Kind::Node(Node::Field | Node::TypeAssertExpr) => last,
            Kind::Node(Node::TypeSpec) => last.filter(|_| first != last),
            Kind::Node(Node::ValueSpec) => self.value_type(tree, above),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        };
        typed.filter(|each| *each == ident)
    }

    fn holder(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        let mut above = at;
        while parent(tree, above) != above {
            above = parent(tree, above);
            if matches!(
                kind(tree, above),
                Kind::Node(Node::TypeSpec | Node::FuncDecl)
            ) {
                return CellsService.node_id(tree.file, above);
            }
        }
        CellsService.node_id(tree.file, above)
    }
}

/// Worker-bound reader for specs.
#[derive(Debug)]
pub(super) struct ResolutionWriter<I, N> {
    /// Recorder selected at worker construction.
    instruments: I,
    /// Worker-selected names.
    names: N,
}
impl<I, N> ResolutionWriter<I, N> {
    /// Bind this reader once for the worker.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}
impl<I: ryo_language::Instruments, N: GoNames> super::interface::WriteResolutions
    for ResolutionWriter<I, N>
{
    fn resolves_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ResolvesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolutionWriter.resolves_rows)
            )));
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Node(Node::Ident))) {
            let Some(typed) = SpecsService.written_as_type(tree, at) else {
                continue;
            };
            let Some(name) = self.names.name_of(tree, words, typed) else {
                continue;
            };
            let Some(definition) = self.binding_of(tree, words, at, name) else {
                continue;
            };
            rows.write(ryo_language::ResolvesRow {
                occurrence: node_cell(tree, at),
                owner: SpecsService.holder(tree, at),
                name,
                definition: node_cell(tree, definition),
                file: tree.file,
                span: span_of(tree, at),
            });
        }
        self.instruments.leave(start, &[]);
    }
}

impl<I, N: GoNames> ResolutionWriter<I, N> {
    /// The name the `TypeSpec` at `spec` declares.
    fn name_of_spec(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Symbol> {
        self.names
            .name_of(tree, symbols, SpecsService.name(tree, spec)?)
    }

    /// The `type` spec of the declaration `declaration` that is named `name`.
    fn spec_named(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        declaration: Position,
        name: Symbol,
    ) -> Option<Position> {
        nodes(tree, declaration).find(|each| {
            kind(tree, *each) == Kind::Node(Node::TypeSpec)
                && self.name_of_spec(tree, symbols, *each) == Some(name)
        })
    }

    /// The type declaration of the scope `scope` that is named `name`.
    fn declares_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        scope: Position,
        name: Symbol,
    ) -> Option<Position> {
        nodes(tree, scope).find_map(|each| match kind(tree, each) {
            Kind::Node(Node::GenDecl) => self.spec_named(tree, symbols, each, name),
            Kind::Node(Node::DeclStmt) => nodes(tree, each)
                .filter(|inner| kind(tree, *inner) == Kind::Node(Node::GenDecl))
                .find_map(|inner| self.spec_named(tree, symbols, inner, name)),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        })
    }

    /// Read the binding of for this declaration.
    fn binding_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
        name: Symbol,
    ) -> Option<Position> {
        let mut above = at;
        while parent(tree, above) != above {
            above = parent(tree, above);
            if matches!(kind(tree, above), Kind::Node(Node::File | Node::BlockStmt))
                && let Some(found) = self.declares_type(tree, symbols, above, name)
            {
                return Some(found);
            }
        }
        None
    }
}
