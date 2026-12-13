//! Implementation of `Specs`.

use super::interface::Specs;
use super::types::{Declares, Underlying};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNames;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;

use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, SiblingOrder};
use crate::domain::tokens::types::Token;
use ryo_language::TreeRead as _;
use ryo_language::{Count, NodeId, Position, Symbol};

/// Provider-bound Specs operations.
#[derive(Clone, Debug)]
pub(crate) struct SpecsService<I, N, C> {
    /// Node identifiers for relation rows.
    cells: C,
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected names for this provider.
    names: N,
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments, N: GoNames> SpecsService<I, N, C> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(cells: C, instruments: I, names: N) -> Self {
        Self {
            cells,
            instruments,
            names,
        }
    }

    /// The name the `TypeSpec` at `spec` declares.
    fn name_of_spec(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Symbol> {
        self.names.name_of(tree, symbols, self.name(tree, spec)?)
    }

    /// The `type` spec of the declaration `declaration` that is named `name`.
    fn spec_named(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        declaration: Position,
        name: Symbol,
    ) -> Option<Position> {
        tree.nodes(declaration).find(|each| {
            tree.kind(*each) == Kind::Node(Node::TypeSpec)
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
        tree.nodes(scope).find_map(|each| match tree.kind(each) {
            Kind::Node(Node::GenDecl) => self.spec_named(tree, symbols, each, name),
            Kind::Node(Node::DeclStmt) => tree
                .nodes(each)
                .filter(|inner| tree.kind(*inner) == Kind::Node(Node::GenDecl))
                .find_map(|inner| self.spec_named(tree, symbols, inner, name)),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        })
    }
}

/// How many names the `ValueSpec` at `spec` declares: one more than the commas before its `=`.
fn name_count(tree: &WalkedTree<'_, impl ryo_language::Instruments>, spec: Position) -> Count {
    Count::from(
        1 + tree
            .tokens(spec)
            .take_while(|each| each.token != Token::Assign)
            .filter(|each| each.token == Token::Comma)
            .count(),
    )
}

impl<C: ryo_language::Cells, I: ryo_language::Instruments, N: GoNames> Specs
    for SpecsService<I, N, C>
{
    fn declares(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Declares> {
        tree.tokens(tree.parent(spec)).find_map(|each| {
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
        tree.nodes(spec).take(usize::from(name_count(tree, spec)))
    }

    fn value_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let given = tree.nodes(spec).nth(usize::from(name_count(tree, spec)))?;
        match tree.token(spec, Token::Assign) {
            Some(assign) if tree.before(assign, given) == SiblingOrder::Before => None,
            Some(_) | None => Some(given),
        }
    }

    fn declared_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        tree.nodes(spec).last()
    }

    fn underlying(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Underlying {
        if tree.token(spec, Token::Assign).is_some() {
            return Underlying::Alias;
        }
        match self.declared_type(tree, spec).map(|each| tree.kind(each)) {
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
        tree.nodes(spec)
            .next()
            .filter(|each| tree.kind(*each) == Kind::Node(Node::Ident))
    }

    fn import_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        let mut each = tree.nodes(spec);
        let first = each.next()?;
        (each.next().is_some() && tree.kind(first) == Kind::Node(Node::Ident)).then_some(first)
    }

    fn import_path(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position> {
        tree.nodes(spec)
            .find(|each| tree.kind(*each) == Kind::Node(Node::BasicLit))
    }

    fn written_as_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Option<Position> {
        let above = tree.parent(ident);
        let mut siblings = tree.nodes(above);
        let first = siblings.next();
        let last = tree.nodes(above).last();
        let typed = match tree.kind(above) {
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

    fn binding_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
        name: Symbol,
    ) -> Option<Position> {
        let mut above = at;
        while tree.parent(above) != above {
            above = tree.parent(above);
            if matches!(tree.kind(above), Kind::Node(Node::File | Node::BlockStmt))
                && let Some(found) = self.declares_type(tree, symbols, above, name)
            {
                return Some(found);
            }
        }
        None
    }

    fn holder(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        let mut above = at;
        while tree.parent(above) != above {
            above = tree.parent(above);
            if matches!(
                tree.kind(above),
                Kind::Node(Node::TypeSpec | Node::FuncDecl)
            ) {
                return self.cells.node_id(tree.file, above);
            }
        }
        self.cells.node_id(tree.file, above)
    }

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
            let Some(typed) = self.written_as_type(tree, at) else {
                continue;
            };
            let Some(name) = self.names.name_of(tree, words, typed) else {
                continue;
            };
            let Some(definition) = self.binding_of(tree, words, at, name) else {
                continue;
            };
            rows.write(ryo_language::ResolvesRow {
                occurrence: self.cells.node_id(tree.file, at),
                owner: self.holder(tree, at),
                name,
                definition: self.cells.node_id(tree.file, definition),
                file: tree.file,
                span: tree.span_of(at),
            });
        }
        self.instruments.leave(start, &[]);
    }
}
