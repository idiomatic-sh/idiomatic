//! Implementation of `BindingsServicePort`: binding definitions, resolutions, states, and phases.

use super::constants::{
    ALTERNATIVE, ALTERNATIVE_DECLARATIONS, BUILTIN, BUILTINS, DECLARATIONS, UNBOUND, UNIQUE,
    UNIQUE_DECLARATION,
};
use super::interface::BindingsServicePort;
use super::types::Definition;
use crate::domain::file_view::types::{ReferenceFact, TypeScriptFile};
use crate::domain::model::types::{BindingIndex, BoundName, IndexState};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{DeclarationKind, NameText, Offset, ParameterKind, Position, Symbol};
use std::cell::{Ref, RefCell};

/// Looks up the lazily computed semantic reference fact at `at`, if any.
fn reference_fact<'a>(
    tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<&'a ReferenceFact> {
    let refs = &tree.semantics?.references;
    match refs.binary_search_by_key(&at, |entry| entry.at) {
        Ok(idx) => refs.get(idx),
        Err(_) => None,
    }
}

/// Looks up the primary declaration offset for a redeclared binding identifier at `at`, if any.
fn redeclaration_of(
    tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<Offset> {
    let redecls = &tree.semantics?.redeclarations;
    match redecls.binary_search_by_key(&at, |entry| entry.at) {
        Ok(idx) => redecls.get(idx).map(|entry| entry.first),
        Err(_) => None,
    }
}

/// Reads bindings with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct BindingsService<I, S, N, L> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, S, N, L> BindingsService<I, S, N, L>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, syntax: S, names: N, scopes: L) -> Self {
        Self {
            instruments,
            syntax,
            names,
            scopes,
        }
    }
}

impl<I, S, N, L> BindingsServicePort for BindingsService<I, S, N, L>
where
    I: ryo_language::Instruments,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;

    fn definitions<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Definition> + 'a {
        let element_kind = self.syntax.kind(tree, at);
        let declares = DECLARATIONS.contains(&element_kind);
        let owner = if matches!(
            element_kind,
            Kind::Node(Node::FunctionExpression | Node::ClassExpression | Node::CatchClause)
        ) {
            at
        } else {
            self.scopes.enclosing(tree, at)
        };
        let declaration = self.names.declaration_kind(tree, at);
        let callable = matches!(
            element_kind,
            Kind::Node(
                Node::FunctionDeclaration
                    | Node::FunctionExpression
                    | Node::ArrowFunctionExpression
                    | Node::TSDeclareFunction
                    | Node::TSEmptyBodyFunctionExpression
            )
        );
        let parameters = callable
            .then(|| self.names.parameters(tree, at))
            .into_iter()
            .flatten()
            .flat_map(move |parameter| {
                self.names
                    .bindings(tree, parameter)
                    .map(move |binding| (parameter, binding))
            })
            .filter(move |(parameter, _)| {
                self.syntax.parameter_kind(tree, *parameter) != ParameterKind::Receiver
            })
            .map(move |(parameter, binding)| Definition {
                id: parameter,
                binding,
                owner: at,
                kind: DeclarationKind::Parameter,
            });
        let named = declares
            && !matches!(
                element_kind,
                Kind::Node(Node::ArrowFunctionExpression | Node::TSEmptyBodyFunctionExpression)
            );
        named
            .then(|| self.names.declared(tree, at))
            .into_iter()
            .flatten()
            .map(move |binding| Definition {
                id: at,
                binding,
                owner,
                kind: declaration,
            })
            .chain(parameters)
    }

    fn indexed<'m>(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        cell: &'m RefCell<BindingIndex>,
    ) -> Ref<'m, BindingIndex> {
        if cell.borrow().state == IndexState::Pending {
            let mark = self
                .instruments
                .enter(ryo_language::PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(BindingsService.indexed)
                )));
            let mut index = cell.borrow_mut();
            for at in self.syntax.positions(tree) {
                for definition in self.definitions(tree, at) {
                    index.names.push(BoundName {
                        start: self.syntax.start_of(tree, definition.binding),
                        at: definition.id,
                        redeclares: redeclaration_of(tree, definition.binding),
                    });
                }
            }
            index.names.sort_unstable_by_key(|name| {
                (name.redeclares.unwrap_or(name.start), name.start, name.at)
            });
            index.state = IndexState::Indexed;
            drop(index);
            self.instruments.leave(mark, &[]);
        }
        cell.borrow()
    }

    fn candidates<'i>(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        index: &'i BindingIndex,
        at: Position,
    ) -> &'i [BoundName] {
        let Some(first) = reference_fact(tree, at).and_then(|fact| fact.declaration) else {
            return &[];
        };
        let key = |name: &BoundName| name.redeclares.unwrap_or(name.start);
        let from = index.names.partition_point(|name| key(name) < first);
        let to = index.names.partition_point(|name| key(name) <= first);
        index.names.get(from..to).unwrap_or_default()
    }

    fn declaration(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        index: &BindingIndex,
        at: Position,
    ) -> Option<Position> {
        let first = reference_fact(tree, at).and_then(|fact| fact.declaration)?;
        self.candidates(tree, index, at)
            .iter()
            .find(|name| name.start == first)
            .map(|name| name.at)
    }

    fn context(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        let word = reference_fact(tree, at)?.flags;
        Some(self.syntax.derived(symbols, word))
    }

    fn state(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        index: &BindingIndex,
        at: Position,
    ) -> Symbol {
        let name = self.names.identifier(tree, symbols, at);
        let word = if reference_fact(tree, at).is_some_and(|fact| fact.declaration.is_some()) {
            if self.candidates(tree, index, at).len() > 1 {
                ALTERNATIVE_DECLARATIONS
            } else {
                UNIQUE_DECLARATION
            }
        } else if self
            .syntax
            .text_of(symbols, name)
            .is_some_and(|name| BUILTINS.binary_search(&<&str>::from(name)).is_ok())
        {
            BUILTIN
        } else {
            UNBOUND
        };
        self.syntax.derived(symbols, NameText::from(word))
    }

    fn phase(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        let mut above = self.syntax.parent(tree, at);
        while above != self.syntax.parent(tree, above)
            && !matches!(
                self.syntax.kind(tree, above),
                Kind::Node(
                    Node::FunctionDeclaration
                        | Node::FunctionExpression
                        | Node::ArrowFunctionExpression
                        | Node::TSDeclareFunction
                        | Node::TSEmptyBodyFunctionExpression
                )
            )
        {
            above = self.syntax.parent(tree, above);
        }
        above
    }

    fn certainty(
        &self,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        candidates: &[BoundName],
    ) -> Symbol {
        let word = if candidates.len() > 1 {
            ALTERNATIVE
        } else {
            UNIQUE
        };
        self.syntax.derived(symbols, NameText::from(word))
    }
}
