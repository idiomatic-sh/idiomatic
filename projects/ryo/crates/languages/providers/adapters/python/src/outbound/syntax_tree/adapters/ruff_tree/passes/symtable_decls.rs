//! Same-scope declaration collection, NFKC identifier newtypes, and future-flag helpers for `symtable_check`.

use super::super::constants::{
    ANNOTATIONS_IMPORT, EMPTY_STR, FUTURE_MODULE, SEMANTIC_AUX_SOFT_CAP,
};
use super::super::schemas;
use super::super::types::IdentSlice;
use compact_str::CompactString;
use core::borrow::Borrow;
use ruff_python_ast::{ExceptHandler, Expr, Stmt, StmtGlobal, StmtNonlocal};
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{ByteSpan, Flag, Offset};
use std::borrow::Cow;

/// Upper bound on keyword/parameter counts checked via zero-alloc O(k^2) stack scan.
pub(super) const SMALL_IDENT_SCAN_LIMIT: usize = 8;

/// Lexical scope classification matching `CPython`'s `PySTEntryObject` block types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockKind {
    /// Module-level top scope.
    Module,
    /// Class body namespace.
    Class,
    /// Function or async function body scope.
    Function,
}

/// Borrowed-or-owned PEP 3131 NFKC-normalized Python identifier.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct NormIdent<'a>(pub(super) Cow<'a, str>);

impl<'a> NormIdent<'a> {
    /// Normalize a raw Python identifier slice to NFKC, borrowing ASCII directly.
    #[inline]
    pub(super) fn from_raw(raw: IdentSlice<'a>) -> Self {
        Self(schemas::nfkc_ident(raw.0))
    }

    /// Borrow the normalized identifier text as an [`IdentSlice`].
    #[inline]
    pub(super) fn as_slice(&self) -> IdentSlice<'_> {
        IdentSlice(self.0.as_ref())
    }

    /// Convert into an owned normalized identifier for long-lived binding sets.
    #[inline]
    pub(super) fn into_owned(self) -> OwnedNormIdent {
        OwnedNormIdent(CompactString::new(self.0.as_ref()))
    }
}

/// Owned PEP 3131 NFKC-normalized Python identifier stored in scope/pattern sets.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct OwnedNormIdent(pub(super) CompactString);

impl Borrow<str> for OwnedNormIdent {
    #[inline]
    fn borrow(&self) -> &str {
        self.0.as_str()
    }
}

/// Count of initialized slots in a stack-allocated [`SmallIdentBuf`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct SmallSeenCount(usize);

/// Stack-allocated bounded set of up to [`SMALL_IDENT_SCAN_LIMIT`] raw identifier slices.
pub(super) struct SmallIdentBuf<'a> {
    /// Recorded identifier slices in `[..len]`.
    slots: [IdentSlice<'a>; SMALL_IDENT_SCAN_LIMIT],
    /// Number of initialized entries in `slots`.
    len: SmallSeenCount,
}

impl<'a> SmallIdentBuf<'a> {
    /// Construct an empty stack-allocated identifier buffer.
    pub(super) const fn new() -> Self {
        Self {
            slots: [IdentSlice(EMPTY_STR); SMALL_IDENT_SCAN_LIMIT],
            len: SmallSeenCount(0),
        }
    }

    /// Record `raw`, returning `Flag::Raised` if an NFKC-equivalent name was already recorded.
    pub(super) fn record_duplicate(&mut self, raw: IdentSlice<'a>) -> Flag {
        if let Some(prefix) = self.slots.get(..self.len.0) {
            for prev in prefix {
                if same_nfkc_ident(*prev, raw) == Flag::Raised {
                    return Flag::Raised;
                }
            }
        }
        if let Some(slot) = self.slots.get_mut(self.len.0) {
            *slot = raw;
            self.len.0 += 1;
        }
        Flag::Lowered
    }
}

/// One NFKC-normalized identifier occurrence paired with its AST source range.
pub(super) struct DeclOccurrence<'a> {
    /// NFKC-normalized identifier text.
    pub(super) name: NormIdent<'a>,
    /// Source byte range of the identifier token.
    pub(super) range: TextRange,
}

/// Collected same-scope `global`, `nonlocal`, and simple `AnnAssign` declarations.
pub(super) struct ScopeDecls<'a> {
    /// Every identifier occurrence from a `StmtGlobal` in this scope.
    pub(super) global_occurrences: Vec<DeclOccurrence<'a>>,
    /// Every identifier occurrence from a `StmtNonlocal` in this scope.
    pub(super) nonlocal_occurrences: Vec<DeclOccurrence<'a>>,
    /// Every identifier occurrence from a simple `StmtAnnAssign` target in this scope.
    pub(super) annotated_targets: Vec<DeclOccurrence<'a>>,
    /// Reusable iterative statement stack for [`ScopeDecls::collect`].
    stmt_stack: Vec<&'a Stmt>,
}

impl<'a> ScopeDecls<'a> {
    /// Allocate an empty same-scope declaration collector.
    pub(super) const fn empty() -> Self {
        Self {
            global_occurrences: Vec::new(),
            nonlocal_occurrences: Vec::new(),
            annotated_targets: Vec::new(),
            stmt_stack: Vec::new(),
        }
    }

    /// Clear all collected declaration buffers while bounding retained heap capacity.
    pub(super) fn reset(&mut self) {
        self.global_occurrences.clear();
        if self.global_occurrences.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.global_occurrences.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.nonlocal_occurrences.clear();
        if self.nonlocal_occurrences.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.nonlocal_occurrences.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.annotated_targets.clear();
        if self.annotated_targets.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.annotated_targets.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.stmt_stack.clear();
        if self.stmt_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.stmt_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
    }

    /// Record every identifier listed in one `StmtGlobal` statement.
    fn record_global(&mut self, glob: &'a StmtGlobal) {
        for name in &glob.names {
            let norm = NormIdent::from_raw(IdentSlice(name.as_str()));
            self.global_occurrences.push(DeclOccurrence {
                name: norm,
                range: name.range(),
            });
        }
    }

    /// Record every identifier listed in one `StmtNonlocal` statement (or emit a module-level diagnostic).
    fn record_nonlocal(
        &mut self,
        nonloc: &'a StmtNonlocal,
        block: BlockKind,
        out: &mut Vec<ByteSpan>,
    ) {
        if block == BlockKind::Module {
            out.push(span_of(nonloc.range()));
            return;
        }
        for name in &nonloc.names {
            let norm = NormIdent::from_raw(IdentSlice(name.as_str()));
            self.nonlocal_occurrences.push(DeclOccurrence {
                name: norm,
                range: name.range(),
            });
        }
    }

    /// Iteratively collect same-scope `global`, `nonlocal`, and simple `AnnAssign` targets without crossing scopes.
    pub(super) fn collect(&mut self, stmts: &'a [Stmt], block: BlockKind, out: &mut Vec<ByteSpan>) {
        self.stmt_stack.clear();
        if self.stmt_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.stmt_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.stmt_stack.extend(stmts.iter().rev());
        while let Some(stmt) = self.stmt_stack.pop() {
            match stmt {
                Stmt::Global(glob) => self.record_global(glob),
                Stmt::Nonlocal(nonloc) => self.record_nonlocal(nonloc, block, out),
                Stmt::AnnAssign(ann) => {
                    if ann.simple
                        && let Expr::Name(target) = ann.target.as_ref()
                    {
                        let norm = NormIdent::from_raw(IdentSlice(target.id.as_str()));
                        self.annotated_targets.push(DeclOccurrence {
                            name: norm,
                            range: target.range(),
                        });
                    }
                }
                Stmt::If(stmt_if) => {
                    self.stmt_stack.extend(
                        stmt_if
                            .elif_else_clauses
                            .iter()
                            .rev()
                            .flat_map(|clause| clause.body.iter().rev()),
                    );
                    self.stmt_stack.extend(stmt_if.body.iter().rev());
                }
                Stmt::For(stmt_for) => {
                    self.stmt_stack.extend(stmt_for.orelse.iter().rev());
                    self.stmt_stack.extend(stmt_for.body.iter().rev());
                }
                Stmt::While(stmt_while) => {
                    self.stmt_stack.extend(stmt_while.orelse.iter().rev());
                    self.stmt_stack.extend(stmt_while.body.iter().rev());
                }
                Stmt::With(stmt_with) => {
                    self.stmt_stack.extend(stmt_with.body.iter().rev());
                }
                Stmt::Try(stmt_try) => {
                    self.stmt_stack.extend(stmt_try.finalbody.iter().rev());
                    self.stmt_stack.extend(stmt_try.orelse.iter().rev());
                    self.stmt_stack
                        .extend(stmt_try.handlers.iter().rev().flat_map(|handler| {
                            let ExceptHandler::ExceptHandler(except_handler) = handler;
                            except_handler.body.iter().rev()
                        }));
                    self.stmt_stack.extend(stmt_try.body.iter().rev());
                }
                Stmt::Match(stmt_match) => {
                    self.stmt_stack.extend(
                        stmt_match
                            .cases
                            .iter()
                            .rev()
                            .flat_map(|case| case.body.iter().rev()),
                    );
                }
                Stmt::FunctionDef(_)
                | Stmt::ClassDef(_)
                | Stmt::Return(_)
                | Stmt::Delete(_)
                | Stmt::Assign(_)
                | Stmt::AugAssign(_)
                | Stmt::TypeAlias(_)
                | Stmt::Raise(_)
                | Stmt::Assert(_)
                | Stmt::Import(_)
                | Stmt::ImportFrom(_)
                | Stmt::Expr(_)
                | Stmt::Pass(_)
                | Stmt::Break(_)
                | Stmt::Continue(_)
                | Stmt::IpyEscapeCommand(_) => {}
            }
        }
    }
}

/// Compare two Python identifiers for PEP 3131 NFKC equality with a zero-alloc ASCII fast path.
#[inline]
pub(super) fn same_nfkc_ident(left: IdentSlice<'_>, right: IdentSlice<'_>) -> Flag {
    if left.0 == right.0 {
        return Flag::Raised;
    }
    if left.0.is_ascii() && right.0.is_ascii() {
        return Flag::Lowered;
    }
    if schemas::nfkc_ident(left.0) == schemas::nfkc_ident(right.0) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Convert a Ruff `TextRange` into a Ryo `ByteSpan`.
pub(super) fn span_of(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Determine whether a module body activates `from __future__ import annotations` per PEP 236/563.
pub(super) fn module_has_future_annotations(body: &[Stmt]) -> Flag {
    let mut stmt_idx = 0_usize;
    if let Some(Stmt::Expr(expr_stmt)) = body.first()
        && matches!(expr_stmt.value.as_ref(), Expr::StringLiteral(_))
    {
        stmt_idx = 1;
    }
    let mut alias_idx = 0_usize;
    while let Some(Stmt::ImportFrom(imp)) = body.get(stmt_idx) {
        if imp.is_lazy || imp.level != 0 || imp.module.as_deref() != Some(FUTURE_MODULE) {
            break;
        }
        if let Some(alias) = imp.names.get(alias_idx) {
            if alias.name.as_str() == ANNOTATIONS_IMPORT {
                return Flag::Raised;
            }
            alias_idx += 1;
        } else {
            stmt_idx += 1;
            alias_idx = 0;
        }
    }
    Flag::Lowered
}

/// Active nesting depth count for one comprehension iteration variable.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct CompTargetDepth(u32);

/// Starting offset into [`CompTargetStack::entries`] for one comprehension frame.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct CompFrameStart(usize);

/// O(1)-lookup stack of enclosing comprehension target frames for walrus validation.
pub(super) struct CompTargetStack {
    /// Flat list of bound comprehension target names across all active frames.
    entries: Vec<OwnedNormIdent>,
    /// Starting index into `entries` for each active comprehension frame.
    frame_starts: Vec<CompFrameStart>,
    /// Reference-counted active names across all active frames.
    counts: FxHashMap<OwnedNormIdent, CompTargetDepth>,
}

impl CompTargetStack {
    /// Construct an empty comprehension target stack.
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::new(),
            frame_starts: Vec::new(),
            counts: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Open a new comprehension target frame at the current entry watermark.
    pub(super) fn begin_frame(&mut self) {
        self.frame_starts.push(CompFrameStart(self.entries.len()));
    }

    /// Iteratively record all NFKC-normalized identifier names bound by `root` into the top frame.
    pub(super) fn record_target_expr<'ast>(
        &mut self,
        root: &'ast Expr,
        target_stack: &mut Vec<&'ast Expr>,
    ) {
        target_stack.push(root);
        while let Some(target) = target_stack.pop() {
            if let Expr::Name(name) = target {
                let owned = NormIdent::from_raw(IdentSlice(name.id.as_str())).into_owned();
                if let Some(depth) = self.counts.get_mut(owned.0.as_str()) {
                    depth.0 = depth.0.saturating_add(1);
                } else {
                    let prev = self.counts.insert(
                        OwnedNormIdent(CompactString::new(owned.0.as_str())),
                        CompTargetDepth(1),
                    );
                    debug_assert!(prev.is_none(), "fresh comprehension target must not exist");
                }
                self.entries.push(owned);
            } else if let Expr::Tuple(tup) = target {
                target_stack.extend(tup.elts.iter().rev());
            } else if let Expr::List(list) = target {
                target_stack.extend(list.elts.iter().rev());
            } else if let Expr::Starred(st) = target {
                target_stack.push(&st.value);
            } else {
                // Non-binding target shapes (attributes/subscripts) bind no comprehension variable.
            }
        }
    }

    /// Pop the innermost comprehension target frame and decrement active counts.
    pub(super) fn pop_frame(&mut self) -> Flag {
        let Some(start) = self.frame_starts.pop() else {
            return Flag::Lowered;
        };
        for name in self.entries.drain(start.0..) {
            let remove = if let Some(depth) = self.counts.get_mut(name.0.as_str()) {
                depth.0 = depth.0.saturating_sub(1);
                depth.0 == 0
            } else {
                false
            };
            if remove {
                let removed = self.counts.remove(name.0.as_str());
                debug_assert!(removed.is_some(), "comprehension target count must exist");
            }
        }
        Flag::Raised
    }

    /// Check in O(1) whether `name` is bound by any active enclosing comprehension target.
    #[inline]
    pub(super) fn has_target(&self, name: IdentSlice<'_>) -> Flag {
        if self.counts.get(name.0).is_some() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
