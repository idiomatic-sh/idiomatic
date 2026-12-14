//! Implementation of `SpecsServicePort`.

use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::spec_lookup::interface::SpecLookupServicePort;
use crate::domain::syntax::service::{kind, nodes, parent};
use crate::domain::syntax::service::{kind_bits, node_cell, span_of};
use crate::domain::syntax::types::Kind;
use ryo_language::TreeRead as _;
use ryo_language::{Position, Symbol};

/// Project rows using the worker's specs lookup.
pub(super) struct SpecsService<I, R, N> {
    /// Recorder for delivery through the last row.
    instruments: I,
    /// Syntax lookup.
    specs: R,
    /// Name resolution.
    names: N,
}
impl<I: ryo_language::Instruments, R: SpecLookupServicePort, N: GoNamesServicePort>
    SpecsService<I, R, N>
{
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
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Symbol> {
        self.names
            .name_of(tree, symbols, self.specs.name(tree, spec)?)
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

impl<I: ryo_language::Instruments, R: SpecLookupServicePort, N: GoNamesServicePort>
    super::interface::SpecsServicePort for SpecsService<I, R, N>
{
    fn resolves_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ResolvesRow> + 'a {
        let measurement = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ResolutionWriter.resolves_rows)
        )));
        tree.table
            .ids_of_kind(kind_bits(Kind::Node(Node::Ident)))
            .iter()
            .filter_map(move |&at| {
                let _span = &measurement;
                let typed = self.specs.written_as_type(tree, at)?;
                let name = self.names.name_of(tree, words, typed)?;
                let definition = self.binding_of(tree, words, at, name)?;
                Some(ryo_language::ResolvesRow {
                    occurrence: node_cell(tree, at),
                    owner: self.specs.holder(tree, at),
                    name,
                    definition: node_cell(tree, definition),
                    file: tree.file,
                    span: span_of(tree, at),
                })
            })
    }
}
