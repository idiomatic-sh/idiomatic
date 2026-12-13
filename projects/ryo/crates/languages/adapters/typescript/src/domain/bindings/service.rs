//! Implementation of `Bindings`: binding definitions, resolutions, states, and phases.

use super::constants::{
    ALTERNATIVE, ALTERNATIVE_DECLARATIONS, BUILTIN, BUILTINS, DECLARATIONS, UNBOUND, UNIQUE,
    UNIQUE_DECLARATION,
};
use super::interface::Bindings;
use super::types::Definition;
use crate::domain::file_view::types::{ReferenceFact, TypeScriptFile};
use crate::domain::model::types::{BindingIndex, BoundName, IndexState};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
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

/// Binding operations for one request on a linked worker.
#[derive(Debug)]
pub(crate) struct BindingsService<'i, I, N> {
    /// Kit borrowed from the current worker.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> BindingsService<'i, I, N> {
    /// Bind the worker kit without building the file index.
    #[must_use = "returns the binding reader"]
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> Bindings for BindingsService<'_, I, N> {
    fn definitions<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Definition> + 'a {
        let element_kind = SyntaxReadingService.kind(tree, at);
        let declares = DECLARATIONS.contains(&element_kind);
        let owner = if matches!(
            element_kind,
            Kind::Node(Node::FunctionExpression | Node::ClassExpression | Node::CatchClause)
        ) {
            at
        } else {
            ScopesService::new(self.instruments, self.names).enclosing(tree, at)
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
                SyntaxReadingService.parameter_kind(tree, *parameter) != ParameterKind::Receiver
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
            for at in SyntaxReadingService.positions(tree) {
                for definition in self.definitions(tree, at) {
                    index.names.push(BoundName {
                        start: SyntaxReadingService.start_of(tree, definition.binding),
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
        Some(SyntaxReadingService.derived(symbols, word))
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
        } else if SyntaxReadingService
            .text_of(symbols, name)
            .is_some_and(|name| BUILTINS.binary_search(&<&str>::from(name)).is_ok())
        {
            BUILTIN
        } else {
            UNBOUND
        };
        SyntaxReadingService.derived(symbols, NameText::from(word))
    }

    fn phase(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        let mut above = SyntaxReadingService.parent(tree, at);
        while above != SyntaxReadingService.parent(tree, above)
            && !matches!(
                SyntaxReadingService.kind(tree, above),
                Kind::Node(
                    Node::FunctionDeclaration
                        | Node::FunctionExpression
                        | Node::ArrowFunctionExpression
                        | Node::TSDeclareFunction
                        | Node::TSEmptyBodyFunctionExpression
                )
            )
        {
            above = SyntaxReadingService.parent(tree, above);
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
        SyntaxReadingService.derived(symbols, NameText::from(word))
    }
}
