//! Implementation of `SpecsServicePort`.

use super::interface::SpecsServicePort;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ChildNodes;
use crate::domain::syntax::types::Kind;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ResolvesRow;
use ryo_language::Symbol;
/// Project rows using the worker's specs lookup.
pub(super) struct SpecsService<I, R, N> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    specs: R,
    /// Name resolution.
    names: N,
}
impl<I: Instruments, R: SpecLookupServicePort, N: GoNamesServicePort> SpecsService<I, R, N> {
    /// Bind once per worker.
    pub(super) const fn new(instruments: I, specs: R, names: N) -> Self {
        Self {
            instruments,
            specs,
            names,
        }
    }
    /// The name the `TypeSpec` at `spec` declares.
    fn name_of_spec(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        spec: Position,
    ) -> Option<Symbol> {
        let name = Option::from(self.specs.name(tree, spec))?;
        Option::from(self.names.name_of(tree, symbols, name))
    }

    /// The `type` spec of the declaration `declaration` that is named `name`.
    fn spec_named(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        declaration: Position,
        name: Symbol,
    ) -> Option<Position> {
        ChildNodes::from((tree.table, declaration)).find(|each| {
            Kind::from((tree.table, *each)) == Kind::Node(Node::TypeSpec)
                && self.name_of_spec(tree, symbols, *each) == Some(name)
        })
    }

    /// The type declaration of the scope `scope` that is named `name`.
    fn declares_type(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        scope: Position,
        name: Symbol,
    ) -> Option<Position> {
        ChildNodes::from((tree.table, scope)).find_map(|each| {
            match Kind::from((tree.table, each)) {
                Kind::Node(Node::GenDecl) => self.spec_named(tree, symbols, each, name),
                Kind::Node(Node::DeclStmt) => ChildNodes::from((tree.table, each))
                    .filter(|inner| Kind::from((tree.table, *inner)) == Kind::Node(Node::GenDecl))
                    .find_map(|inner| self.spec_named(tree, symbols, inner, name)),
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
            }
        })
    }

    /// Read the binding of for this declaration.
    fn binding_of(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        at: Position,
        name: Symbol,
    ) -> Option<Position> {
        let mut above = at;
        while Element::from((tree.table, above)).parent != above {
            above = Element::from((tree.table, above)).parent;
            if matches!(
                Kind::from((tree.table, above)),
                Kind::Node(Node::File | Node::BlockStmt)
            ) && let Some(found) = self.declares_type(tree, symbols, above, name)
            {
                return Some(found);
            }
        }
        None
    }
}

impl<I: Instruments, R: SpecLookupServicePort, N: GoNamesServicePort> SpecsServicePort
    for SpecsService<I, R, N>
{
    fn resolves_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ResolvesRow> + 'a {
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ResolutionWriter.resolves_rows)
        )));
        tree.table[syntax_types::kind_bits(Kind::Node(Node::Ident))]
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let typed = Option::from(self.specs.written_as_type(tree, at))?;
                let name = Option::from(self.names.name_of(tree, words, typed))?;
                let definition = self.binding_of(tree, words, at, name)?;
                Some(ResolvesRow {
                    occurrence: self.names.node(tree, at),
                    owner: self.specs.holder(tree, at),
                    name,
                    definition: self.names.node(tree, definition),
                    file: tree.file,
                    span: Element::from((tree.table, at)).span,
                })
            })
    }
}
