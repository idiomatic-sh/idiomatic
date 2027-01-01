//! Iterative O(1)-stack AST dismantler for owned `ruff_python_ast` trees.
//!
//! `ruff_python_ast` stores recursive `Box<Expr>`, `ThinVec<Stmt>`, `Box<Pattern>`, and
//! `Box<InterpolatedStringFormatSpec>` children whose compiler-generated `Drop` recurses linearly
//! with AST depth (overflowing an 8 MiB native stack on ~300,000-operator chains). Moving child
//! nodes onto a heap worklist before dropping parent shells guarantees constant native stack usage.

use super::super::types::{AnnotationIdx, AnnotationOrigin, DecodedAnnotationText, ScopedSpan};
use ruff_python_ast::{
    Arguments, AtomicNodeIndex, Comprehension, Decorator, ExceptHandler, Expr, ExprNoneLiteral,
    FStringPartMut, InterpolatedStringElement, InterpolatedStringElements, Mod, ModExpression,
    Parameters, Pattern, Stmt, TypeParam, TypeParams,
};
use ruff_python_parser::Parsed;
use ruff_text_size::{TextRange, TextSize};
use rustc_hash::FxHashMap;
use ryo_language::ByteSpan;
use ryo_language::connection::errors::WalkError;

/// Source-text backing for one parsed PEP 484 stringized annotation.
pub(crate) enum AnnotationSource {
    /// Parsed directly from the main file slice; every `TextRange` is an exact main-file byte offset.
    Direct,
    /// Parsed from a decoded/unescaped string; every node reports `outer_span` in the main file.
    Decoded {
        /// Decoded Python expression text.
        text: DecodedAnnotationText,
        /// Enclosing string literal span in the main file.
        outer_span: ByteSpan,
    },
}

/// One parsed PEP 484 stringized annotation sub-AST owned for the duration of a file walk.
pub(crate) struct ParsedAnnotation {
    /// Parsed expression AST and pre-lexed tokens for this annotation.
    pub(crate) parsed: Parsed<ModExpression>,
    /// Direct main-file slice vs decoded buffer + outer span mapping.
    pub(crate) source: AnnotationSource,
    /// Enclosing tree origin (`Main` or outer `SubAst`) owning the enclosing string literal.
    pub(crate) parent_origin: AnnotationOrigin,
    /// Raw byte span of the enclosing string literal within `parent_origin`.
    pub(crate) parent_span: ByteSpan,
}

/// Per-file table of parsed PEP 484 stringized annotation sub-ASTs.
pub(crate) struct StringAnnotations {
    /// Owned parsed annotation sub-ASTs in discovery order.
    pub(crate) entries: Vec<ParsedAnnotation>,
    /// Lookup from enclosing string literal's `(origin, raw_span)` to its parsed sub-AST index.
    pub(crate) by_span: FxHashMap<ScopedSpan, AnnotationIdx>,
    /// Top-level main-file annotation indices sorted by `(parent_span.start, parent_span.end)`.
    pub(crate) main_roots: Vec<AnnotationIdx>,
    /// Nested child annotation indices per `AnnotationIdx::0`, each sorted by `(parent_span.start, parent_span.end)`.
    pub(crate) sub_children: Vec<Vec<AnnotationIdx>>,
}

impl Drop for StringAnnotations {
    fn drop(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let mut dismantler = Dismantler {
            stack: Vec::with_capacity(8),
        };
        for entry in self.entries.drain(..) {
            dismantler
                .stack
                .push(DismantleWork::Expr(*entry.parsed.into_syntax().body));
            dismantler.drain();
        }
    }
}

/// Heap worklist item dismantled iteratively without native-stack recursion.
enum DismantleWork {
    /// Statement node whose nested statements, expressions, and patterns must be extracted.
    Stmt(Stmt),
    /// Expression node whose nested expressions and interpolated strings must be extracted.
    Expr(Expr),
    /// Structural `match` pattern whose nested patterns and expressions must be extracted.
    Pattern(Pattern),
    /// Boxed interpolated string elements (`FString`, `TString`, or nested `FormatSpec`).
    Interp(InterpolatedStringElements),
}

/// Owned state inside [`GuardedParsedMod`] ensuring iterative dismantling on drop.
enum OwnedParsedMod {
    /// Live parsed module borrowed during a single file walk.
    Live(Parsed<Mod>),
    /// Already extracted and dismantled inside `Drop`.
    Dismantled,
}

/// RAII wrapper around `Parsed<Mod>` that dismantles its AST iteratively on drop.
pub(in super::super) struct GuardedParsedMod(OwnedParsedMod);

impl GuardedParsedMod {
    /// Wrap a freshly parsed Ruff module for O(1)-stack iterative destruction.
    pub(in super::super) const fn new(parsed: Parsed<Mod>) -> Self {
        Self(OwnedParsedMod::Live(parsed))
    }

    /// Borrow the live `Parsed<Mod>` prior to drop.
    pub(in super::super) fn parsed(&self) -> Result<&Parsed<Mod>, WalkError> {
        match &self.0 {
            OwnedParsedMod::Live(parsed) => Ok(parsed),
            OwnedParsedMod::Dismantled => Err(WalkError::Library),
        }
    }
}

impl Drop for GuardedParsedMod {
    fn drop(&mut self) {
        if let OwnedParsedMod::Live(parsed) =
            core::mem::replace(&mut self.0, OwnedParsedMod::Dismantled)
        {
            dismantle_mod(parsed.into_syntax());
        }
    }
}

/// Heap-backed iterative AST dismantler avoiding native-stack recursion on drop.
struct Dismantler {
    /// Explicit worklist of owned AST nodes awaiting extraction.
    stack: Vec<DismantleWork>,
}

impl Dismantler {
    /// Drain all worklist items in O(1) native stack space.
    pub(super) fn drain(&mut self) {
        while let Some(item) = self.stack.pop() {
            match item {
                DismantleWork::Stmt(stmt) => {
                    if matches!(
                        stmt,
                        Stmt::For(_)
                            | Stmt::While(_)
                            | Stmt::If(_)
                            | Stmt::With(_)
                            | Stmt::Match(_)
                            | Stmt::Try(_)
                    ) {
                        self.dismantle_control_stmt(stmt);
                    } else {
                        self.dismantle_stmt(stmt);
                    }
                }
                DismantleWork::Expr(expr) => {
                    if matches!(
                        expr,
                        Expr::Dict(_)
                            | Expr::Set(_)
                            | Expr::List(_)
                            | Expr::Tuple(_)
                            | Expr::ListComp(_)
                            | Expr::SetComp(_)
                            | Expr::DictComp(_)
                            | Expr::Generator(_)
                            | Expr::Call(_)
                            | Expr::FString(_)
                            | Expr::TString(_)
                            | Expr::Slice(_)
                    ) {
                        self.dismantle_compound_expr(expr);
                    } else {
                        self.dismantle_expr(expr);
                    }
                }
                DismantleWork::Pattern(pat) => self.dismantle_pattern(pat),
                DismantleWork::Interp(mut elements) => self.dismantle_interp(&mut elements),
            }
        }
    }

    /// Push all expressions owned by `decorators` onto the worklist.
    fn push_decorators(&mut self, decorators: impl IntoIterator<Item = Decorator>) {
        self.stack.extend(
            decorators
                .into_iter()
                .map(|dec| DismantleWork::Expr(dec.expression)),
        );
    }

    /// Push all expressions owned by `args` onto the worklist.
    fn push_arguments(&mut self, args: Arguments) {
        self.stack
            .extend(args.args.into_iter().map(DismantleWork::Expr));
        self.stack.extend(
            args.keywords
                .into_iter()
                .map(|kw| DismantleWork::Expr(kw.value)),
        );
    }

    /// Push all default and annotation expressions owned by `params` onto the worklist.
    fn push_parameters(&mut self, params: Parameters) {
        for param in params
            .posonlyargs
            .into_iter()
            .chain(params.args)
            .chain(params.kwonlyargs)
        {
            if let Some(ann) = param.parameter.annotation {
                self.stack.push(DismantleWork::Expr(*ann));
            }
            if let Some(def) = param.default {
                self.stack.push(DismantleWork::Expr(*def));
            }
        }
        if let Some(vararg) = params.vararg
            && let Some(ann) = vararg.annotation
        {
            self.stack.push(DismantleWork::Expr(*ann));
        }
        if let Some(kwarg) = params.kwarg
            && let Some(ann) = kwarg.annotation
        {
            self.stack.push(DismantleWork::Expr(*ann));
        }
    }

    /// Push all bound and default expressions owned by `type_params` onto the worklist.
    fn push_type_params(&mut self, type_params: TypeParams) {
        for param in type_params.type_params {
            match param {
                TypeParam::TypeVar(tv) => {
                    if let Some(bound) = tv.bound {
                        self.stack.push(DismantleWork::Expr(*bound));
                    }
                    if let Some(def) = tv.default {
                        self.stack.push(DismantleWork::Expr(*def));
                    }
                }
                TypeParam::TypeVarTuple(tvt) => {
                    if let Some(def) = tvt.default {
                        self.stack.push(DismantleWork::Expr(*def));
                    }
                }
                TypeParam::ParamSpec(ps) => {
                    if let Some(def) = ps.default {
                        self.stack.push(DismantleWork::Expr(*def));
                    }
                }
            }
        }
    }

    /// Push all expressions owned by comprehension clauses onto the worklist.
    fn push_comprehensions(&mut self, comps: impl IntoIterator<Item = Comprehension>) {
        for comp in comps {
            self.stack.push(DismantleWork::Expr(comp.target));
            self.stack.push(DismantleWork::Expr(comp.iter));
            self.stack
                .extend(comp.ifs.into_iter().map(DismantleWork::Expr));
        }
    }

    /// Extract child expressions and nested format specs from `elements` in place.
    fn dismantle_interp(&mut self, elements: &mut InterpolatedStringElements) {
        for elt in elements {
            if let InterpolatedStringElement::Interpolation(interp) = elt {
                let placeholder = Expr::NoneLiteral(ExprNoneLiteral {
                    node_index: AtomicNodeIndex::NONE,
                    range: TextRange::new(TextSize::new(0_u32), TextSize::new(0_u32)),
                });
                let expr = core::mem::replace(interp.expression.as_mut(), placeholder);
                self.stack.push(DismantleWork::Expr(expr));
                if let Some(spec) = interp.format_spec.take() {
                    self.stack.push(DismantleWork::Interp(spec.elements));
                }
            }
        }
    }

    /// Extract child nodes of control-flow statements (`For`, `While`, `If`, `With`, `Match`, `Try`).
    fn dismantle_control_stmt(&mut self, stmt: Stmt) {
        match stmt {
            Stmt::For(node) => {
                self.stack.push(DismantleWork::Expr(*node.target));
                self.stack.push(DismantleWork::Expr(*node.iter));
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
                self.stack
                    .extend(node.orelse.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::While(node) => {
                self.stack.push(DismantleWork::Expr(*node.test));
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
                self.stack
                    .extend(node.orelse.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::If(node) => {
                self.stack.push(DismantleWork::Expr(*node.test));
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
                for clause in node.elif_else_clauses {
                    if let Some(test) = clause.test {
                        self.stack.push(DismantleWork::Expr(test));
                    }
                    self.stack
                        .extend(clause.body.into_iter().map(DismantleWork::Stmt));
                }
            }
            Stmt::With(node) => {
                for item in node.items {
                    self.stack.push(DismantleWork::Expr(item.context_expr));
                    if let Some(vars) = item.optional_vars {
                        self.stack.push(DismantleWork::Expr(*vars));
                    }
                }
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::Match(node) => {
                self.stack.push(DismantleWork::Expr(*node.subject));
                for case in node.cases {
                    self.stack.push(DismantleWork::Pattern(case.pattern));
                    if let Some(guard) = case.guard {
                        self.stack.push(DismantleWork::Expr(*guard));
                    }
                    self.stack
                        .extend(case.body.into_iter().map(DismantleWork::Stmt));
                }
            }
            Stmt::Try(node) => {
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
                for handler in node.handlers {
                    let ExceptHandler::ExceptHandler(except_handler) = handler;
                    if let Some(ty) = except_handler.type_ {
                        self.stack.push(DismantleWork::Expr(*ty));
                    }
                    self.stack
                        .extend(except_handler.body.into_iter().map(DismantleWork::Stmt));
                }
                self.stack
                    .extend(node.orelse.into_iter().map(DismantleWork::Stmt));
                self.stack
                    .extend(node.finalbody.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Extract child nodes of one non-control [`Stmt`] onto the worklist.
    fn dismantle_stmt(&mut self, stmt: Stmt) {
        match stmt {
            Stmt::FunctionDef(node) => {
                self.push_decorators(node.decorator_list);
                if let Some(tp) = node.type_params {
                    self.push_type_params(*tp);
                }
                self.push_parameters(*node.parameters);
                if let Some(ret) = node.returns {
                    self.stack.push(DismantleWork::Expr(*ret));
                }
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::ClassDef(node) => {
                self.push_decorators(node.decorator_list);
                if let Some(tp) = node.type_params {
                    self.push_type_params(*tp);
                }
                if let Some(args) = node.arguments {
                    self.push_arguments(*args);
                }
                self.stack
                    .extend(node.body.into_iter().map(DismantleWork::Stmt));
            }
            Stmt::Return(node) => {
                if let Some(val) = node.value {
                    self.stack.push(DismantleWork::Expr(*val));
                }
            }
            Stmt::Delete(node) => {
                self.stack
                    .extend(node.targets.into_iter().map(DismantleWork::Expr));
            }
            Stmt::TypeAlias(node) => {
                self.stack.push(DismantleWork::Expr(*node.name));
                if let Some(tp) = node.type_params {
                    self.push_type_params(*tp);
                }
                self.stack.push(DismantleWork::Expr(*node.value));
            }
            Stmt::Assign(node) => {
                self.stack
                    .extend(node.targets.into_iter().map(DismantleWork::Expr));
                self.stack.push(DismantleWork::Expr(*node.value));
            }
            Stmt::AugAssign(node) => {
                self.stack.push(DismantleWork::Expr(*node.target));
                self.stack.push(DismantleWork::Expr(*node.value));
            }
            Stmt::AnnAssign(node) => {
                self.stack.push(DismantleWork::Expr(*node.target));
                self.stack.push(DismantleWork::Expr(*node.annotation));
                if let Some(val) = node.value {
                    self.stack.push(DismantleWork::Expr(*val));
                }
            }
            Stmt::Raise(node) => {
                if let Some(exc) = node.exc {
                    self.stack.push(DismantleWork::Expr(*exc));
                }
                if let Some(cause) = node.cause {
                    self.stack.push(DismantleWork::Expr(*cause));
                }
            }
            Stmt::Assert(node) => {
                self.stack.push(DismantleWork::Expr(*node.test));
                if let Some(msg) = node.msg {
                    self.stack.push(DismantleWork::Expr(*msg));
                }
            }
            Stmt::Expr(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Match(_)
            | Stmt::Try(_)
            | Stmt::Import(_)
            | Stmt::ImportFrom(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }

    /// Extract child nodes of collection, comprehension, call, and interpolated-string expressions.
    fn dismantle_compound_expr(&mut self, expr: Expr) {
        match expr {
            Expr::Dict(node) => {
                for item in node.items {
                    if let Some(key) = item.key {
                        self.stack.push(DismantleWork::Expr(key));
                    }
                    self.stack.push(DismantleWork::Expr(item.value));
                }
            }
            Expr::Set(node) => self
                .stack
                .extend(node.elts.into_iter().map(DismantleWork::Expr)),
            Expr::List(node) => self
                .stack
                .extend(node.elts.into_iter().map(DismantleWork::Expr)),
            Expr::Tuple(node) => self
                .stack
                .extend(node.elts.into_iter().map(DismantleWork::Expr)),
            Expr::ListComp(node) => {
                self.stack.push(DismantleWork::Expr(*node.elt));
                self.push_comprehensions(node.generators);
            }
            Expr::SetComp(node) => {
                self.stack.push(DismantleWork::Expr(*node.elt));
                self.push_comprehensions(node.generators);
            }
            Expr::DictComp(node) => {
                if let Some(key) = node.key {
                    self.stack.push(DismantleWork::Expr(*key));
                }
                self.stack.push(DismantleWork::Expr(*node.value));
                self.push_comprehensions(node.generators);
            }
            Expr::Generator(node) => {
                self.stack.push(DismantleWork::Expr(*node.elt));
                self.push_comprehensions(node.generators);
            }
            Expr::Call(node) => {
                self.stack.push(DismantleWork::Expr(*node.func));
                self.push_arguments(node.arguments);
            }
            Expr::FString(mut node) => {
                for part in &mut node.value {
                    if let FStringPartMut::FString(fstr) = part {
                        self.dismantle_interp(&mut fstr.elements);
                    }
                }
            }
            Expr::TString(mut node) => {
                for tstr in &mut node.value {
                    self.dismantle_interp(&mut tstr.elements);
                }
            }
            Expr::Slice(node) => {
                if let Some(lo) = node.lower {
                    self.stack.push(DismantleWork::Expr(*lo));
                }
                if let Some(hi) = node.upper {
                    self.stack.push(DismantleWork::Expr(*hi));
                }
                if let Some(step) = node.step {
                    self.stack.push(DismantleWork::Expr(*step));
                }
            }
            Expr::BoolOp(_)
            | Expr::Named(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::Lambda(_)
            | Expr::If(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::Attribute(_)
            | Expr::Subscript(_)
            | Expr::Starred(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Name(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Extract child nodes of one simple [`Expr`] onto the worklist.
    fn dismantle_expr(&mut self, expr: Expr) {
        match expr {
            Expr::BoolOp(node) => self
                .stack
                .extend(node.values.into_iter().map(DismantleWork::Expr)),
            Expr::Named(node) => {
                self.stack.push(DismantleWork::Expr(*node.target));
                self.stack.push(DismantleWork::Expr(*node.value));
            }
            Expr::BinOp(node) => {
                self.stack.push(DismantleWork::Expr(*node.left));
                self.stack.push(DismantleWork::Expr(*node.right));
            }
            Expr::UnaryOp(node) => self.stack.push(DismantleWork::Expr(*node.operand)),
            Expr::Lambda(node) => {
                if let Some(params) = node.parameters {
                    self.push_parameters(*params);
                }
                self.stack.push(DismantleWork::Expr(*node.body));
            }
            Expr::If(node) => {
                self.stack.push(DismantleWork::Expr(*node.test));
                self.stack.push(DismantleWork::Expr(*node.body));
                self.stack.push(DismantleWork::Expr(*node.orelse));
            }
            Expr::Await(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Expr::Yield(node) => {
                if let Some(val) = node.value {
                    self.stack.push(DismantleWork::Expr(*val));
                }
            }
            Expr::YieldFrom(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Expr::Compare(node) => {
                self.stack
                    .extend(node.operands.into_iter().map(DismantleWork::Expr));
            }
            Expr::Attribute(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Expr::Subscript(node) => {
                self.stack.push(DismantleWork::Expr(*node.value));
                self.stack.push(DismantleWork::Expr(*node.slice));
            }
            Expr::Starred(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Expr::Dict(_)
            | Expr::Set(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Call(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::Slice(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Name(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Extract child nodes of one [`Pattern`] onto the worklist.
    fn dismantle_pattern(&mut self, pat: Pattern) {
        match pat {
            Pattern::MatchValue(node) => self.stack.push(DismantleWork::Expr(*node.value)),
            Pattern::MatchSequence(node) => {
                self.stack
                    .extend(node.patterns.into_iter().map(DismantleWork::Pattern));
            }
            Pattern::MatchMapping(node) => {
                self.stack
                    .extend(node.keys.into_iter().map(DismantleWork::Expr));
                self.stack
                    .extend(node.patterns.into_iter().map(DismantleWork::Pattern));
            }
            Pattern::MatchClass(node) => {
                self.stack.push(DismantleWork::Expr(*node.cls));
                self.stack.extend(
                    node.arguments
                        .patterns
                        .into_iter()
                        .map(DismantleWork::Pattern),
                );
                self.stack.extend(
                    node.arguments
                        .keywords
                        .into_iter()
                        .map(|kw| DismantleWork::Pattern(kw.pattern)),
                );
            }
            Pattern::MatchAs(node) => {
                if let Some(inner) = node.pattern {
                    self.stack.push(DismantleWork::Pattern(*inner));
                }
            }
            Pattern::MatchOr(node) => {
                self.stack
                    .extend(node.patterns.into_iter().map(DismantleWork::Pattern));
            }
            Pattern::MatchSingleton(_) | Pattern::MatchStar(_) => {}
        }
    }
}

/// Iteratively dismantle an owned `ruff_python_ast::Mod` in O(1) native stack space.
pub(in super::super) fn dismantle_mod(module: Mod) {
    let mut stack = Vec::new();
    match module {
        Mod::Module(mod_body) => {
            stack.extend(mod_body.body.into_iter().map(DismantleWork::Stmt));
        }
        Mod::Expression(expr_mod) => {
            stack.push(DismantleWork::Expr(*expr_mod.body));
        }
    }
    let mut dismantler = Dismantler { stack };
    dismantler.drain();
}
