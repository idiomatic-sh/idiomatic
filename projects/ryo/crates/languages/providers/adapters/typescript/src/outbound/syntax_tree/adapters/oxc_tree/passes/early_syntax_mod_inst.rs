//! Iterative `BindingPattern` identifier iterator and `TSModuleDeclaration` value-instantiation cache.

use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, Declaration, Statement, TSModuleDeclaration,
    TSModuleDeclarationBody,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;

/// Soft capacity cap retained on `ModuleInstSolver::pending` after truncating an instantiated block.
const PENDING_RETAIN_CAP: usize = 64_usize;

/// First pending pattern stored inline to avoid heap allocation for simple `BindingIdentifier`s.
enum FirstPat<'a> {
    /// Inline slot already consumed.
    Empty,
    /// Unvisited root pattern.
    Pending(&'a BindingPattern<'a>),
}

/// Zero-callback iterative iterator yielding every `BindingIdentifier` inside a `BindingPattern`.
pub(super) struct BindingPatIter<'a> {
    /// Inline root pattern (avoids `Vec` allocation for simple bindings).
    first: FirstPat<'a>,
    /// Explicit worklist stack used only for destructuring or default patterns.
    stack: Vec<&'a BindingPattern<'a>>,
}

impl<'a> BindingPatIter<'a> {
    /// Start iterating over all `BindingIdentifier`s in `pat`.
    #[inline]
    pub(super) const fn new(pat: &'a BindingPattern<'a>) -> Self {
        Self {
            first: FirstPat::Pending(pat),
            stack: Vec::new(),
        }
    }
}

impl<'a> Iterator for BindingPatIter<'a> {
    type Item = &'a BindingIdentifier<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let cur = match core::mem::replace(&mut self.first, FirstPat::Empty) {
                FirstPat::Pending(pat) => pat,
                FirstPat::Empty => self.stack.pop()?,
            };
            match cur {
                BindingPattern::BindingIdentifier(ident) => return Some(ident),
                BindingPattern::AssignmentPattern(assign) => self.stack.push(&assign.left),
                BindingPattern::ObjectPattern(obj) => {
                    if let Some(rest) = &obj.rest {
                        self.stack.push(&rest.argument);
                    }
                    self.stack
                        .extend(obj.properties.iter().rev().map(|prop| &prop.value));
                }
                BindingPattern::ArrayPattern(arr) => {
                    if let Some(rest) = &arr.rest {
                        self.stack.push(&rest.argument);
                    }
                    self.stack.extend(arr.elements.iter().rev().flatten());
                }
            }
        }
    }
}

/// Runtime value-instantiation classification of a TypeScript `namespace` / `module`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ModuleInstantiation {
    /// Contains only type-level or non-instantiated declarations.
    TypeOnly,
    /// Contains at least one runtime-instantiated declaration or statement.
    Instantiated,
}

/// Memoized `TSModuleDeclaration` value-instantiation table keyed by arena address (O(N) total).
pub(super) struct ModuleInstCache {
    /// Cached instantiation verdict per visited `TSModuleDeclaration` arena address.
    entries: FxHashMap<Address, ModuleInstantiation>,
}

/// Outcome of trying to resolve one `TSModuleDeclaration`'s instantiation immediately.
enum ModuleResolution {
    /// Instantiation status is already known and stored in the memo table.
    Resolved(ModuleInstantiation),
    /// Deferred until pushed nested `TSModuleDeclaration` children finish.
    Deferred,
}

/// Start index into `ModuleInstSolver::pending` for one deferred namespace frame.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct PendingStart(usize);

/// Active frame in iterative post-order `TSModuleDeclaration` instantiation evaluation.
#[derive(Clone, Copy)]
struct ModuleInstFrame {
    /// Arena address of the `TSModuleDeclaration` being evaluated.
    addr: Address,
    /// Start index in `pending` for this frame's remaining nested namespace children.
    pending_start: PendingStart,
}

/// Iterative post-order solver for `TSModuleDeclaration` value-instantiation classification.
struct ModuleInstSolver<'a, 'c> {
    /// Active ancestor namespace frames awaiting nested namespace verdicts.
    frames: Vec<ModuleInstFrame>,
    /// Pending nested namespace children queued for evaluation.
    pending: Vec<&'a TSModuleDeclaration<'a>>,
    /// Memoized verdict cache keyed by arena address.
    cache: &'c mut ModuleInstCache,
}

/// Classification of one statement inside a `TSModuleBlock`.
enum StmtInstClass<'a> {
    /// Statement is non-instantiated and introduces no nested namespace.
    NonInstantiated,
    /// Statement is a nested namespace whose instantiation must be evaluated.
    NestedNamespace(&'a TSModuleDeclaration<'a>),
    /// Statement produces runtime instantiation.
    Instantiated,
}

/// Classify whether one statement inside a `TSModuleBlock` contributes runtime instantiation.
fn classify_module_stmt<'a>(stmt: &'a Statement<'a>) -> StmtInstClass<'a> {
    match stmt {
        Statement::TSTypeAliasDeclaration(_)
        | Statement::TSInterfaceDeclaration(_)
        | Statement::ImportDeclaration(_)
        | Statement::EmptyStatement(_) => StmtInstClass::NonInstantiated,
        Statement::TSEnumDeclaration(en) => {
            if en.r#const {
                StmtInstClass::NonInstantiated
            } else {
                StmtInstClass::Instantiated
            }
        }
        Statement::TSModuleDeclaration(inner) => StmtInstClass::NestedNamespace(inner),
        Statement::ExportNamedDeclaration(exp) => {
            if exp.export_kind.is_type() {
                return StmtInstClass::NonInstantiated;
            }
            let Some(decl) = &exp.declaration else {
                return StmtInstClass::NonInstantiated;
            };
            match decl {
                Declaration::TSTypeAliasDeclaration(_) | Declaration::TSInterfaceDeclaration(_) => {
                    StmtInstClass::NonInstantiated
                }
                Declaration::TSEnumDeclaration(en) => {
                    if en.r#const {
                        StmtInstClass::NonInstantiated
                    } else {
                        StmtInstClass::Instantiated
                    }
                }
                Declaration::TSModuleDeclaration(inner) => StmtInstClass::NestedNamespace(inner),
                Declaration::VariableDeclaration(_)
                | Declaration::FunctionDeclaration(_)
                | Declaration::ClassDeclaration(_)
                | Declaration::TSGlobalDeclaration(_)
                | Declaration::TSImportEqualsDeclaration(_) => StmtInstClass::Instantiated,
            }
        }
        Statement::ExportAllDeclaration(exp) => {
            if exp.export_kind.is_type() {
                StmtInstClass::NonInstantiated
            } else {
                StmtInstClass::Instantiated
            }
        }
        Statement::BlockStatement(_)
        | Statement::BreakStatement(_)
        | Statement::ContinueStatement(_)
        | Statement::DebuggerStatement(_)
        | Statement::DoWhileStatement(_)
        | Statement::ExpressionStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::ForStatement(_)
        | Statement::IfStatement(_)
        | Statement::LabeledStatement(_)
        | Statement::ReturnStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::ThrowStatement(_)
        | Statement::TryStatement(_)
        | Statement::WhileStatement(_)
        | Statement::WithStatement(_)
        | Statement::VariableDeclaration(_)
        | Statement::FunctionDeclaration(_)
        | Statement::ClassDeclaration(_)
        | Statement::TSGlobalDeclaration(_)
        | Statement::TSImportEqualsDeclaration(_)
        | Statement::ExportDefaultDeclaration(_)
        | Statement::TSExportAssignment(_)
        | Statement::TSNamespaceExportDeclaration(_) => StmtInstClass::Instantiated,
    }
}

impl<'a> ModuleInstSolver<'a, '_> {
    /// Resolve one `TSModuleDeclaration` immediately from `cache`/direct body or defer onto `frames`.
    fn try_resolve_module(&mut self, decl: &'a TSModuleDeclaration<'a>) -> ModuleResolution {
        let addr = AstKind::TSModuleDeclaration(decl).address();
        if let Some(&cached) = self.cache.entries.get(&addr) {
            return ModuleResolution::Resolved(cached);
        }
        let Some(body) = &decl.body else {
            self.cache
                .entries
                .extend([(addr, ModuleInstantiation::Instantiated)]);
            return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
        };
        match body {
            TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
                let inner_addr = AstKind::TSModuleDeclaration(inner).address();
                if let Some(&cached) = self.cache.entries.get(&inner_addr) {
                    self.cache.entries.extend([(addr, cached)]);
                    return ModuleResolution::Resolved(cached);
                }
                let pending_start = PendingStart(self.pending.len());
                self.pending.push(inner);
                self.frames.push(ModuleInstFrame {
                    addr,
                    pending_start,
                });
                ModuleResolution::Deferred
            }
            TSModuleDeclarationBody::TSModuleBlock(block) => {
                let pending_start = PendingStart(self.pending.len());
                for stmt in &block.body {
                    match classify_module_stmt(stmt) {
                        StmtInstClass::NonInstantiated => {}
                        StmtInstClass::NestedNamespace(inner) => self.pending.push(inner),
                        StmtInstClass::Instantiated => {
                            self.pending.truncate(pending_start.0);
                            if self.pending.capacity() > PENDING_RETAIN_CAP {
                                self.pending.shrink_to(PENDING_RETAIN_CAP);
                            }
                            self.cache
                                .entries
                                .extend([(addr, ModuleInstantiation::Instantiated)]);
                            return ModuleResolution::Resolved(ModuleInstantiation::Instantiated);
                        }
                    }
                }
                if self.pending.len() == pending_start.0 {
                    self.cache
                        .entries
                        .extend([(addr, ModuleInstantiation::TypeOnly)]);
                    return ModuleResolution::Resolved(ModuleInstantiation::TypeOnly);
                }
                self.frames.push(ModuleInstFrame {
                    addr,
                    pending_start,
                });
                ModuleResolution::Deferred
            }
        }
    }
}

impl ModuleInstCache {
    /// Construct an empty cache with zero heap allocations until a namespace is encountered.
    pub(super) fn empty() -> Self {
        Self {
            entries: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Iteratively determine and memoize whether a `TSModuleDeclaration` is value-instantiated in O(N) total time.
    pub(super) fn classify_module_instantiation<'a>(
        &mut self,
        decl: &'a TSModuleDeclaration<'a>,
    ) -> Result<ModuleInstantiation, WalkError> {
        let root_addr = AstKind::TSModuleDeclaration(decl).address();
        if let Some(&cached) = self.entries.get(&root_addr) {
            return Ok(cached);
        }
        let mut solver = ModuleInstSolver {
            frames: Vec::with_capacity(8),
            pending: Vec::with_capacity(8),
            cache: self,
        };
        match solver.try_resolve_module(decl) {
            ModuleResolution::Resolved(status) => return Ok(status),
            ModuleResolution::Deferred => {}
        }
        while let Some(&top) = solver.frames.last() {
            if solver.pending.len() < top.pending_start.0 {
                return Err(WalkError::Library);
            }
            if solver.pending.len() == top.pending_start.0 {
                solver
                    .frames
                    .truncate(solver.frames.len().saturating_sub(1));
                solver
                    .cache
                    .entries
                    .extend([(top.addr, ModuleInstantiation::TypeOnly)]);
                continue;
            }
            let Some(child) = solver.pending.pop() else {
                return Err(WalkError::Library);
            };
            match solver.try_resolve_module(child) {
                ModuleResolution::Deferred
                | ModuleResolution::Resolved(ModuleInstantiation::TypeOnly) => {}
                ModuleResolution::Resolved(ModuleInstantiation::Instantiated) => {
                    solver.cache.entries.extend(
                        solver
                            .frames
                            .drain(..)
                            .map(|frame| (frame.addr, ModuleInstantiation::Instantiated)),
                    );
                    return Ok(ModuleInstantiation::Instantiated);
                }
            }
        }
        Ok(ModuleInstantiation::TypeOnly)
    }
}
