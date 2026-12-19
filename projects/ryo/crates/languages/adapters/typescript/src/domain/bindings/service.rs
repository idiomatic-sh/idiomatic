//! Implementation of `BindingsServicePort`: binding definitions, resolutions, states, and phases.
use super::constants::{
    ALTERNATIVE, ALTERNATIVE_DECLARATIONS, BUILTIN, BUILTINS, DECLARATIONS, READ_WRITE, TYPE,
    UNBOUND, UNIQUE, UNIQUE_DECLARATION, VALUE, WRITE,
};
use super::interface::BindingsServicePort;
use super::types::{BindingCertainty, BindingState, BindingWordCache, CachedSymbol, Definition};
use crate::domain::file_view::types::{ReferenceFact, TypeScriptFile};
use crate::domain::model::types::{BindingIndex, BoundName, IndexState};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::DeclarationKind;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;

/// Looks up the lazily computed semantic reference fact at `at`, if any.
fn reference_fact<'a>(tree: &'a TypeScriptFile<'_>, at: Position) -> Option<&'a ReferenceFact> {
    let refs = &tree.semantics?.references;
    match refs.binary_search_by_key(&at, |entry| entry.at) {
        Ok(idx) => refs.get(idx),
        Err(_) => None,
    }
}

/// Looks up the primary declaration offset for a redeclared binding identifier at `at`, if any.
#[inline]
fn redeclaration_of(tree: &TypeScriptFile<'_>, at: Position) -> Option<Offset> {
    let redecls = &tree.semantics?.redeclarations;
    if redecls.is_empty() {
        return None;
    }
    match redecls.binary_search_by_key(&at, |entry| entry.at) {
        Ok(idx) => redecls.get(idx).map(|entry| entry.first),
        Err(_) => None,
    }
}

/// Whether `kind` opens an execution phase boundary (function body).
#[inline]
const fn is_phase_boundary(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Node(
            Node::FunctionDeclaration
                | Node::FunctionExpression
                | Node::ArrowFunctionExpression
                | Node::TSDeclareFunction
                | Node::TSEmptyBodyFunctionExpression
        )
    )
}

/// Looks up the slice of `BoundName` entries sharing primary declaration start `first`.
#[inline]
fn candidates_slice(index: &BindingIndex, first: Offset) -> &[BoundName] {
    let key = |name: &BoundName| name.redeclares.unwrap_or(name.start);
    let from = index.names.partition_point(|name| key(name) < first);
    let Some(rest) = index.names.get(from..) else {
        return &[];
    };
    let count = rest.iter().take_while(|name| key(name) == first).count();
    rest.get(..count).map_or(&[], |slice| slice)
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
    I: Instruments,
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

impl<I, S, N, L> BindingsService<I, S, N, L>
where
    I: Instruments,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    /// Interns `word` into `slot` on first use and reuses the cached `Symbol` thereafter.
    #[inline]
    fn intern_cached(
        &self,
        symbols: &mut WordSink<'_>,
        slot: &mut CachedSymbol,
        word: NameText<'static>,
    ) -> Symbol {
        match *slot {
            CachedSymbol::Interned(symbol) => symbol,
            CachedSymbol::Uninterned => {
                let symbol = self.syntax.derived(symbols, word);
                *slot = CachedSymbol::Interned(symbol);
                symbol
            }
        }
    }

    /// Indexes all directly declared binding identifiers of declaration `at`.
    fn index_named(&self, tree: &TypeScriptFile<'_>, at: Position, index: &mut BindingIndex) {
        for binding in self.names.declared(tree, at) {
            index.names.push(BoundName {
                start: self.syntax.start_of(tree, binding),
                at,
                redeclares: redeclaration_of(tree, binding),
            });
        }
    }

    /// Indexes all non-receiver parameter binding identifiers of callable node `at`.
    fn index_parameters(&self, tree: &TypeScriptFile<'_>, at: Position, index: &mut BindingIndex) {
        for parameter in self.names.parameters(tree, at) {
            if self.syntax.parameter_kind(tree, parameter) == ParameterKind::Receiver {
                continue;
            }
            for binding in self.names.bindings(tree, parameter) {
                index.names.push(BoundName {
                    start: self.syntax.start_of(tree, binding),
                    at: parameter,
                    redeclares: redeclaration_of(tree, binding),
                });
            }
        }
    }
}

impl<I, S, N, L> BindingsServicePort for BindingsService<I, S, N, L>
where
    I: Instruments,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;

    fn definitions<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Definition> + 'a {
        let element_kind = self.syntax.kind(tree, at);
        let declares = DECLARATIONS.contains(&element_kind);
        let callable = is_phase_boundary(element_kind);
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
            .then(|| {
                let owner = if matches!(
                    element_kind,
                    Kind::Node(
                        Node::FunctionExpression | Node::ClassExpression | Node::CatchClause
                    )
                ) {
                    at
                } else {
                    self.scopes.enclosing(tree, at)
                };
                let declaration = self.names.declaration_kind(tree, at);
                self.names
                    .declared(tree, at)
                    .map(move |binding| Definition {
                        id: at,
                        binding,
                        owner,
                        kind: declaration,
                    })
            })
            .into_iter()
            .flatten()
            .chain(parameters)
    }

    fn indexed(&self, tree: &TypeScriptFile<'_>, index: &mut BindingIndex) {
        if index.state != IndexState::Pending {
            return;
        }
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BindingsService.indexed)
        )));
        for &decl_kind in DECLARATIONS {
            let callable = is_phase_boundary(decl_kind);
            let named = !matches!(
                decl_kind,
                Kind::Node(Node::ArrowFunctionExpression | Node::TSEmptyBodyFunctionExpression)
            );
            for &at in &tree.table[syntax_types::kind_bits(decl_kind)] {
                if named {
                    self.index_named(tree, at, index);
                }
                if callable {
                    self.index_parameters(tree, at, index);
                }
            }
        }
        index.names.sort_unstable_by_key(|name| {
            (name.redeclares.unwrap_or(name.start), name.start, name.at)
        });
        index.state = IndexState::Indexed;
        self.instruments.leave(mark, &[]);
    }

    #[inline]
    fn candidates_at<'i>(&self, index: &'i BindingIndex, first: Offset) -> &'i [BoundName] {
        candidates_slice(index, first)
    }

    fn declaration(
        &self,
        tree: &TypeScriptFile<'_>,
        index: &BindingIndex,
        at: Position,
    ) -> Option<Position> {
        let first = reference_fact(tree, at).and_then(|fact| fact.declaration)?;
        candidates_slice(index, first)
            .iter()
            .find(|name| name.start == first)
            .map(|name| name.at)
    }

    #[inline]
    fn cached_context(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        word: NameText<'static>,
    ) -> Symbol {
        let slot = match <&str>::from(word) {
            VALUE => &mut cache.value,
            TYPE => &mut cache.r#type,
            WRITE => &mut cache.write,
            READ_WRITE => &mut cache.read_write,
            _ => return self.syntax.derived(symbols, word),
        };
        self.intern_cached(symbols, slot, word)
    }

    #[inline]
    fn classify_reference(
        &self,
        symbols: &WordSink<'_>,
        index: &BindingIndex,
        fact: &ReferenceFact,
        name: Symbol,
    ) -> BindingState {
        if let Some(first) = fact.declaration {
            if candidates_slice(index, first).len() > 1 {
                BindingState::AlternativeDeclarations
            } else {
                BindingState::UniqueDeclaration
            }
        } else if self
            .syntax
            .text_of(symbols, name)
            .is_some_and(|text| BUILTINS.binary_search(&<&str>::from(text)).is_ok())
        {
            BindingState::Builtin
        } else {
            BindingState::Unbound
        }
    }

    #[inline]
    fn cached_state(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        state: BindingState,
    ) -> Symbol {
        let (slot, word) = match state {
            BindingState::UniqueDeclaration => (
                &mut cache.unique_declaration,
                NameText::from(UNIQUE_DECLARATION),
            ),
            BindingState::AlternativeDeclarations => (
                &mut cache.alternative_declarations,
                NameText::from(ALTERNATIVE_DECLARATIONS),
            ),
            BindingState::Builtin => (&mut cache.builtin, NameText::from(BUILTIN)),
            BindingState::Unbound => (&mut cache.unbound, NameText::from(UNBOUND)),
        };
        self.intern_cached(symbols, slot, word)
    }

    fn phase(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position {
        let mut above = self.syntax.parent(tree, at);
        while above != self.syntax.parent(tree, above)
            && !is_phase_boundary(self.syntax.kind(tree, above))
        {
            above = self.syntax.parent(tree, above);
        }
        above
    }

    #[inline]
    fn phase_from_scope(&self, tree: &TypeScriptFile<'_>, scope: Position) -> Position {
        if is_phase_boundary(self.syntax.kind(tree, scope)) {
            scope
        } else {
            self.phase(tree, scope)
        }
    }

    #[inline]
    fn cached_certainty(
        &self,
        symbols: &mut WordSink<'_>,
        cache: &mut BindingWordCache,
        certainty: BindingCertainty,
    ) -> Symbol {
        let (slot, word) = match certainty {
            BindingCertainty::Unique => (&mut cache.unique, NameText::from(UNIQUE)),
            BindingCertainty::Alternative => (&mut cache.alternative, NameText::from(ALTERNATIVE)),
        };
        self.intern_cached(symbols, slot, word)
    }
}
