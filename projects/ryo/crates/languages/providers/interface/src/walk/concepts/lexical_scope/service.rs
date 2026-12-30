//! Arena-indexed `FxHashMap`-backed implementation of [`LexicalScopeServicePort`].

use super::constants::{ADDITIONAL_DECL, PRIMARY_DECL, QUERY_POINT};
use super::interface::LexicalScopeServicePort;
use super::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalAccessCount,
    LexicalScopeCount, LexicalScopeDepth, LexicalScopeId, LexicalSymbolCount, LexicalSymbolId,
    LexicalSymbolLookup, LexicalSymbolName, NamespaceId, ParentScope, RefSpec, SemanticAnchorQuery,
    SymbolResolution, SymbolView,
};
use crate::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use crate::walk::concepts::syntax_tree::schema::SemanticEdge;
use crate::{Flag, SyntaxProperty};
use instrumentation::{Instruments, PointName};
use rustc_hash::FxHashMap;
use ryo_relations::table::types::{ByteSpan, NameText};

/// Composite scope lookup key `(namespace, name)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ScopeKey {
    /// Lexical namespace partitioning symbols within a scope.
    namespace: NamespaceId,
    /// Owned symbol text.
    name: LexicalSymbolName,
}

/// One lexical scope frame inside the flat scope arena.
#[derive(Debug)]
struct ScopeFrame {
    /// Enclosing parent scope, or root sentinel.
    parent: ParentScope,
    /// Nesting depth of this scope frame.
    depth: LexicalScopeDepth,
    /// Direct bindings declared in this scope frame.
    bindings: FxHashMap<ScopeKey, LexicalSymbolId>,
}

/// One declared symbol inside the flat symbol arena.
#[derive(Debug)]
struct SymbolRecord {
    /// Language-neutral binding kind label (e.g. `"variable"`, `"parameter"`).
    kind: NameText<'static>,
    /// Scope frame in which this symbol was declared.
    scope: LexicalScopeId,
    /// Byte span of the symbol's primary declaration identifier.
    primary: ByteSpan,
    /// Byte span of the enclosing AST node for `SemanticEdge::Declaration`.
    primary_node: ByteSpan,
    /// Nearest enclosing shadowed symbol anchor for `SemanticEdge::Shadowed`.
    shadowed_node: AnchorSpan,
    /// Byte spans of additional declarations of the same symbol.
    additional: Vec<ByteSpan>,
    /// Total read references resolved to this symbol.
    reads: LexicalAccessCount,
    /// Total write references resolved to this symbol.
    writes: LexicalAccessCount,
}

/// One recorded occurrence keyed by byte span.
#[derive(Clone, Copy, Debug)]
struct OccurrenceRecord {
    /// Resolved symbol, builtin, or unbound classification.
    resolution: SymbolResolution,
    /// How this occurrence accesses the binding.
    access: BindingAccess,
    /// Reaching declaration anchor span for `SemanticEdge::Declaration`.
    decl_node: AnchorSpan,
}

/// Closed lookup hit for walking the scope chain.
enum LookupHit {
    /// No matching symbol exists in the walked scope chain.
    Absent,
    /// Found a matching symbol in an enclosing or current scope.
    Found {
        /// Scope id containing the binding.
        scope: LexicalScopeId,
        /// Symbol id resolved in `scope`.
        symbol: LexicalSymbolId,
    },
}

/// Profiled arena-indexed lexical scope service.
pub(super) struct LexicalScopeService<I> {
    /// Instrumentation sink measuring scope queries.
    instruments: I,
    /// Flat arena of lexical scope frames.
    scopes: Vec<ScopeFrame>,
    /// Flat arena of declared symbols.
    symbols: Vec<SymbolRecord>,
    /// Map from occurrence byte span to resolution record.
    occurrences: FxHashMap<ByteSpan, OccurrenceRecord>,
    /// Map from scope-introducing AST node span to its scope id.
    node_scopes: FxHashMap<ByteSpan, LexicalScopeId>,
    /// Active lexical scope id.
    current: LexicalScopeId,
}

impl<I: Instruments> LexicalScopeService<I> {
    /// Create a fresh lexical scope service initialized with root scope `0` at depth `0`.
    pub(super) fn new(instruments: I, root_span: ByteSpan) -> Self {
        let mut node_scopes = FxHashMap::default();
        let prev = node_scopes.insert(root_span, LexicalScopeId(0));
        debug_assert!(prev.is_none(), "fresh scope map has no prior root");
        Self {
            instruments,
            scopes: vec![ScopeFrame {
                parent: ParentScope::Root,
                depth: LexicalScopeDepth(0),
                bindings: FxHashMap::default(),
            }],
            symbols: Vec::new(),
            occurrences: FxHashMap::default(),
            node_scopes,
            current: LexicalScopeId(0),
        }
    }

    /// Lookup `(namespace, name)` walking outward from `start_scope`.
    fn lookup_from(
        &self,
        start_scope: LexicalScopeId,
        namespace: NamespaceId,
        name: NameText<'_>,
    ) -> LookupHit {
        let key = ScopeKey {
            namespace,
            name: LexicalSymbolName(Box::from(name.0)),
        };
        let mut cursor = start_scope;
        loop {
            let Some(frame) = self.scopes.get(cursor.0) else {
                return LookupHit::Absent;
            };
            if let Some(&symbol) = frame.bindings.get(&key) {
                return LookupHit::Found {
                    scope: cursor,
                    symbol,
                };
            }
            match frame.parent {
                ParentScope::Root => return LookupHit::Absent,
                ParentScope::Parent(parent) => cursor = parent,
            }
        }
    }

    /// Find the nearest enclosing-scope symbol strictly outside `scope`.
    fn find_shadowed(
        &self,
        scope: LexicalScopeId,
        namespace: NamespaceId,
        name: NameText<'_>,
    ) -> AnchorSpan {
        let Some(frame) = self.scopes.get(scope.0) else {
            return AnchorSpan::Absent;
        };
        let ParentScope::Parent(parent) = frame.parent else {
            return AnchorSpan::Absent;
        };
        match self.lookup_from(parent, namespace, name) {
            LookupHit::Found { symbol, .. } => match self.symbols.get(symbol.0) {
                Some(rec) => AnchorSpan::Found(rec.primary_node),
                None => AnchorSpan::Absent,
            },
            LookupHit::Absent => AnchorSpan::Absent,
        }
    }

    /// Resolve the query value for a bound symbol property.
    fn query_symbol(&self, sym: &SymbolRecord, property: SyntaxProperty) -> SyntaxValue {
        match property {
            SyntaxProperty::BindingId => SyntaxValue::Number(i64::from(sym.primary.start.0).into()),
            SyntaxProperty::BindingKind => SyntaxValue::Text(sym.kind.0.into()),
            SyntaxProperty::BindingState => {
                SyntaxValue::BindingState(if sym.additional.is_empty() {
                    BindingState::UniqueDeclaration
                } else {
                    BindingState::AlternativeDeclarations
                })
            }
            SyntaxProperty::BindingReads | SyntaxProperty::BindingValueReads => {
                SyntaxValue::Number(sym.reads.0.into())
            }
            SyntaxProperty::BindingWrites => SyntaxValue::Number(sym.writes.0.into()),
            SyntaxProperty::BindingDepth => {
                let depth = match self.scopes.get(sym.scope.0) {
                    Some(frame) => frame.depth,
                    None => LexicalScopeDepth(0),
                };
                SyntaxValue::Number(depth.0.into())
            }
            SyntaxProperty::BindingDeclaration => {
                let primary = SyntaxItem {
                    span: sym.primary,
                    key: SyntaxItemKey::Text(PRIMARY_DECL.into()),
                };
                let items: Box<[SyntaxItem]> = core::iter::once(primary)
                    .chain(sym.additional.iter().map(|&extra| SyntaxItem {
                        span: extra,
                        key: SyntaxItemKey::Text(ADDITIONAL_DECL.into()),
                    }))
                    .collect();
                SyntaxValue::Items(items)
            }
            SyntaxProperty::ScopeId => match i64::try_from(sym.scope.0) {
                Ok(id) => SyntaxValue::Number(id.into()),
                Err(_) => SyntaxValue::Absent,
            },
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey => SyntaxValue::Absent,
        }
    }
}

impl<I: Instruments> LexicalScopeServicePort for LexicalScopeService<I> {
    fn current_scope(&self) -> LexicalScopeId {
        self.current
    }

    fn push_scope(&mut self, node_span: ByteSpan) -> LexicalScopeId {
        let parent_depth = match self.scopes.get(self.current.0) {
            Some(frame) => frame.depth,
            None => LexicalScopeDepth(0),
        };
        let next_id = LexicalScopeId(self.scopes.len());
        self.scopes.push(ScopeFrame {
            parent: ParentScope::Parent(self.current),
            depth: LexicalScopeDepth(parent_depth.0.saturating_add(1)),
            bindings: FxHashMap::default(),
        });
        let prev = self.node_scopes.insert(node_span, next_id);
        debug_assert!(
            prev.is_none() || prev == Some(next_id),
            "scope span remapped to a different scope id"
        );
        self.current = next_id;
        next_id
    }

    fn pop_scope(&mut self) -> LexicalScopeId {
        if let Some(frame) = self.scopes.get(self.current.0)
            && let ParentScope::Parent(parent) = frame.parent
        {
            self.current = parent;
        }
        self.current
    }

    fn set_scope(&mut self, scope: LexicalScopeId) {
        if scope.0 < self.scopes.len() {
            self.current = scope;
        }
    }

    fn record_node_scope(&mut self, node_span: ByteSpan) {
        let scope = self.current;
        let prev = self.node_scopes.insert(node_span, scope);
        debug_assert!(
            prev.is_none() || prev == Some(scope),
            "node scope remapped to a different scope id"
        );
    }

    fn declare(&mut self, spec: DeclSpec<'_>) -> DeclOutcome {
        let target_scope = match spec.placement {
            DeclPlacement::CurrentScope => self.current,
            DeclPlacement::RootOrEnclosing => {
                match self.lookup_from(self.current, spec.namespace, spec.name) {
                    LookupHit::Found { scope, .. } => scope,
                    LookupHit::Absent => LexicalScopeId(0),
                }
            }
        };
        let key = ScopeKey {
            namespace: spec.namespace,
            name: LexicalSymbolName(Box::from(spec.name.0)),
        };
        let existing = self
            .scopes
            .get(target_scope.0)
            .and_then(|frame| frame.bindings.get(&key).copied());

        if let Some(sym_id) = existing {
            let mut primary_node = spec.node_span;
            if let Some(sym) = self.symbols.get_mut(sym_id.0) {
                sym.additional.push(spec.decl_span);
                sym.writes.0 = sym.writes.0.saturating_add(1);
                primary_node = sym.primary_node;
            }
            let entry = self
                .occurrences
                .entry(spec.decl_span)
                .insert_entry(OccurrenceRecord {
                    resolution: SymbolResolution::Symbol(sym_id),
                    access: BindingAccess::Declaration,
                    decl_node: AnchorSpan::Found(primary_node),
                });
            debug_assert!(
                entry.get().access == BindingAccess::Declaration,
                "redeclaration occurrence must retain declaration access"
            );
            return DeclOutcome::Redeclared(sym_id);
        }

        let shadowed_node = self.find_shadowed(target_scope, spec.namespace, spec.name);
        let sym_id = LexicalSymbolId(self.symbols.len());
        self.symbols.push(SymbolRecord {
            kind: spec.kind,
            scope: target_scope,
            primary: spec.decl_span,
            primary_node: spec.node_span,
            shadowed_node,
            additional: Vec::new(),
            reads: LexicalAccessCount(0),
            writes: LexicalAccessCount(0),
        });
        if let Some(frame) = self.scopes.get_mut(target_scope.0) {
            let prev = frame.bindings.insert(key, sym_id);
            debug_assert!(
                prev.is_none(),
                "primary binding must not overwrite existing key"
            );
        }
        let entry = self
            .occurrences
            .entry(spec.decl_span)
            .insert_entry(OccurrenceRecord {
                resolution: SymbolResolution::Symbol(sym_id),
                access: BindingAccess::Declaration,
                decl_node: AnchorSpan::Found(spec.node_span),
            });
        debug_assert!(
            entry.get().access == BindingAccess::Declaration,
            "primary occurrence must retain declaration access"
        );
        DeclOutcome::Primary(sym_id)
    }

    fn record_ref(&mut self, spec: RefSpec<'_>) -> SymbolResolution {
        let (resolution, decl_node) =
            match self.lookup_from(self.current, spec.namespace, spec.name) {
                LookupHit::Found { symbol, .. } => {
                    let mut anchor = AnchorSpan::Absent;
                    if let Some(sym) = self.symbols.get_mut(symbol.0) {
                        anchor = AnchorSpan::Found(sym.primary_node);
                        match spec.access {
                            BindingAccess::Read | BindingAccess::Type => {
                                sym.reads.0 = sym.reads.0.saturating_add(1);
                            }
                            BindingAccess::Write => {
                                sym.writes.0 = sym.writes.0.saturating_add(1);
                            }
                            BindingAccess::ReadWrite => {
                                sym.reads.0 = sym.reads.0.saturating_add(1);
                                sym.writes.0 = sym.writes.0.saturating_add(1);
                            }
                            BindingAccess::Declaration => {}
                        }
                    }
                    (SymbolResolution::Symbol(symbol), anchor)
                }
                LookupHit::Absent => match spec.builtin {
                    BuiltinStatus::Builtin => (SymbolResolution::Builtin, AnchorSpan::Absent),
                    BuiltinStatus::User => (SymbolResolution::Unbound, AnchorSpan::Absent),
                },
            };
        let entry = self
            .occurrences
            .entry(spec.span)
            .insert_entry(OccurrenceRecord {
                resolution,
                access: spec.access,
                decl_node,
            });
        debug_assert!(
            entry.get().resolution == resolution,
            "reference occurrence must retain resolved symbol"
        );
        resolution
    }

    fn query(&self, span: ByteSpan, property: SyntaxProperty) -> SyntaxValue {
        self.instruments.measure(PointName::from(QUERY_POINT), || {
            if property == SyntaxProperty::ScopeId
                && let Some(&scope_id) = self.node_scopes.get(&span)
            {
                return match i64::try_from(scope_id.0) {
                    Ok(id) => SyntaxValue::Number(id.into()),
                    Err(_) => SyntaxValue::Absent,
                };
            }
            let Some(&occ) = self.occurrences.get(&span) else {
                return SyntaxValue::Absent;
            };
            if property == SyntaxProperty::BindingAccess {
                return SyntaxValue::BindingAccess(occ.access);
            }
            match occ.resolution {
                SymbolResolution::Builtin => {
                    if property == SyntaxProperty::BindingState {
                        SyntaxValue::BindingState(BindingState::Builtin)
                    } else {
                        SyntaxValue::Absent
                    }
                }
                SymbolResolution::Unbound => {
                    if property == SyntaxProperty::BindingState {
                        SyntaxValue::BindingState(BindingState::Unbound)
                    } else {
                        SyntaxValue::Absent
                    }
                }
                SymbolResolution::Symbol(sym_id) => match self.symbols.get(sym_id.0) {
                    Some(sym) => self.query_symbol(sym, property),
                    None => SyntaxValue::Absent,
                },
            }
        })
    }

    fn semantic_anchor(&self, request: SemanticAnchorQuery) -> AnchorSpan {
        let Some(&occ) = self.occurrences.get(&request.span) else {
            return AnchorSpan::Absent;
        };
        match request.edge {
            SemanticEdge::Declaration => occ.decl_node,
            SemanticEdge::Shadowed => match occ.resolution {
                SymbolResolution::Symbol(sym_id) => match self.symbols.get(sym_id.0) {
                    Some(sym) => sym.shadowed_node,
                    None => AnchorSpan::Absent,
                },
                SymbolResolution::Builtin | SymbolResolution::Unbound => AnchorSpan::Absent,
            },
        }
    }

    fn symbol(&self, id: LexicalSymbolId) -> LexicalSymbolLookup {
        let Some(sym) = self.symbols.get(id.0) else {
            return LexicalSymbolLookup::Absent;
        };
        LexicalSymbolLookup::Found(SymbolView {
            scope: sym.scope,
            kind: sym.kind,
            primary: sym.primary,
            primary_node: sym.primary_node,
            shadowed_node: sym.shadowed_node,
            state: if sym.additional.is_empty() {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            },
            reads: sym.reads,
            writes: sym.writes,
            shadows_outer: if matches!(sym.shadowed_node, AnchorSpan::Found(_)) {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        })
    }

    fn symbol_count(&self) -> LexicalSymbolCount {
        LexicalSymbolCount(self.symbols.len())
    }

    fn scope_count(&self) -> LexicalScopeCount {
        LexicalScopeCount(self.scopes.len())
    }
}
