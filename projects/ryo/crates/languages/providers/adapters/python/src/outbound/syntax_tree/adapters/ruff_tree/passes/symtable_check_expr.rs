//! Iterative expression, parameter, argument, and comprehension checker for `symtable_check`.

use super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::types::IdentSlice;
use super::symtable_decls::{
    self, CompTargetStack, NormIdent, SMALL_IDENT_SCAN_LIMIT, ScopeDecls, SmallIdentBuf,
};
use ruff_python_ast::{
    Arguments, Comprehension, Expr, ExprNamed, FStringPartRef, InterpolatedStringElement,
    Parameters,
};
use ruff_text_size::Ranged as _;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{ByteSpan, Flag};

/// Reason a walrus (`:=`) expression is disallowed in the current AST subtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalrusRule {
    /// Walrus expressions are allowed (subject to enclosing comprehension target checks).
    Allowed,
    /// Inside a postponed annotation (`from __future__ import annotations`) or PEP 695 type param/alias.
    Forbidden,
}

/// Whether PEP 563 postponed evaluation of annotations is active in the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnnotationEval {
    /// Annotations are evaluated eagerly at definition time.
    Eager,
    /// Module prologue enables `from __future__ import annotations`.
    Postponed,
}

/// Total number of declared parameters in a Python function or lambda signature.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(super) struct ParamCount(pub(super) usize);

/// Saved watermark length on [`SymtableChecker::expr_stack`] for bounded iterative draining.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StackMark(usize);

/// Element expression(s) inside a comprehension or generator expression.
#[derive(Clone, Copy)]
pub(super) enum CompElts<'a> {
    /// Single element expression (`[elt ...]`, `{elt ...}`, `(elt ...)`).
    Single(&'a Expr),
    /// Dict comprehension key and value expressions.
    KeyValue(&'a Expr, &'a Expr),
}

/// Explicit worklist item driving iterative expression validation with zero recursion.
pub(super) enum ExprCheckWork<'a> {
    /// Validate one Python expression node.
    Expr(&'a Expr),
    /// Validate an annotation expression with PEP 563 walrus rules.
    Annotation(&'a Expr),
    /// Restore `self.walrus` after leaving an overridden subtree.
    RestoreWalrus(WalrusRule),
    /// Restore `self.comp_targets` after leaving a `lambda` body.
    RestoreComps(CompTargetStack),
    /// Enter a `lambda` body with an isolated comprehension target stack.
    EnterLambdaBody(&'a Expr),
    /// Push comprehension target names after `first.iter` finishes, then visit filters/rest/elts.
    EnterComp {
        /// All comprehension clauses (for collecting target names).
        generators: &'a [Comprehension],
        /// First clause (`iter` already checked in enclosing scope).
        first: &'a Comprehension,
        /// Trailing clauses evaluated inside the comprehension target frame.
        rest: &'a [Comprehension],
        /// Element expression(s) evaluated inside the comprehension target frame.
        elts: CompElts<'a>,
    },
    /// Pop the top comprehension target frame on comprehension exit.
    PopCompTargets,
    /// Queue one trailing comprehension clause (`iter`, `target`, `ifs`) in evaluation order.
    CompClause(&'a Comprehension),
    /// Visit interpolated f-string / t-string elements iteratively.
    Interp(&'a [InterpolatedStringElement]),
}

/// Stateful iterative AST walker verifying `CPython` symtable and compile-time expression constraints.
pub(super) struct SymtableChecker<'ast, 'out> {
    /// Whether module-prologue `from __future__ import annotations` is active.
    annotation_eval: AnnotationEval,
    /// Active comprehension iteration variable sets from enclosing comprehensions.
    pub(super) comp_targets: CompTargetStack,
    /// Active walrus expression legality for the current subtree.
    pub(super) walrus: WalrusRule,
    /// Reusable LIFO expression worklist stack shared across the entire file.
    expr_stack: Vec<ExprCheckWork<'ast>>,
    /// Reusable target-unpacking scratch stack for comprehension bindings.
    comp_target_stack: Vec<&'ast Expr>,
    /// Reusable NFKC identifier set for large (`> 8`) keyword and parameter checks.
    ident_seen: FxHashSet<NormIdent<'ast>>,
    /// Destination buffer for emitted diagnostic spans.
    pub(super) out: &'out mut Vec<ByteSpan>,
}

impl<'ast, 'out> SymtableChecker<'ast, 'out> {
    /// Construct a checker for a module or expression with eager annotation evaluation.
    pub(super) fn new_eager(out: &'out mut Vec<ByteSpan>) -> Self {
        Self {
            annotation_eval: AnnotationEval::Eager,
            comp_targets: CompTargetStack::new(),
            walrus: WalrusRule::Allowed,
            expr_stack: Vec::new(),
            comp_target_stack: Vec::new(),
            ident_seen: FxHashSet::with_hasher(FxBuildHasher),
            out,
        }
    }

    /// Construct a checker for a module with `from __future__ import annotations` active.
    pub(super) fn new_postponed(out: &'out mut Vec<ByteSpan>) -> Self {
        Self {
            annotation_eval: AnnotationEval::Postponed,
            comp_targets: CompTargetStack::new(),
            walrus: WalrusRule::Allowed,
            expr_stack: Vec::new(),
            comp_target_stack: Vec::new(),
            ident_seen: FxHashSet::with_hasher(FxBuildHasher),
            out,
        }
    }

    /// Emit a diagnostic if `target` is a bare starred expression outside a tuple/list.
    pub(super) fn check_bare_starred(&mut self, target: &Expr) {
        if matches!(target, Expr::Starred(_)) {
            self.out.push(symtable_decls::span_of(target.range()));
        }
    }

    /// Check `global` and `nonlocal` declarations against function parameters without per-function sets.
    pub(super) fn check_param_decl_conflicts<'d>(
        &mut self,
        decls: &'d ScopeDecls<'ast>,
        params: &'ast Parameters,
        globals: &FxHashSet<IdentSlice<'d>>,
    ) {
        let param_count = parameter_count(params);
        if param_count.0 == 0 {
            return;
        }
        if param_count.0 <= SMALL_IDENT_SCAN_LIMIT {
            for occ in &decls.global_occurrences {
                if params_contain_nfkc(params, occ.name.as_slice()) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(occ.range));
                }
            }
            for occ in &decls.nonlocal_occurrences {
                let slice = occ.name.as_slice();
                if params_contain_nfkc(params, slice) == Flag::Raised && !globals.contains(&slice) {
                    self.out.push(symtable_decls::span_of(occ.range));
                }
            }
        } else {
            self.ident_seen.clear();
            if self.ident_seen.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.ident_seen.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            collect_param_nfkc_names(params, &mut self.ident_seen);
            for occ in &decls.global_occurrences {
                if self.ident_seen.contains(&occ.name) {
                    self.out.push(symtable_decls::span_of(occ.range));
                }
            }
            for occ in &decls.nonlocal_occurrences {
                if self.ident_seen.contains(&occ.name) && !globals.contains(&occ.name.as_slice()) {
                    self.out.push(symtable_decls::span_of(occ.range));
                }
            }
        }
    }

    /// Iteratively validate one expression under the active `self.walrus` rule.
    pub(super) fn check_expr(&mut self, expr: &'ast Expr) {
        if is_leaf_expr(expr) == Flag::Raised {
            return;
        }
        let base = StackMark(self.expr_stack.len());
        self.expr_stack.push(ExprCheckWork::Expr(expr));
        self.drain_expr_to(base);
    }

    /// Iteratively validate one expression under an explicit temporary `WalrusRule`.
    pub(super) fn check_expr_with_walrus(&mut self, expr: &'ast Expr, rule: WalrusRule) {
        if is_leaf_expr(expr) == Flag::Raised {
            return;
        }
        let prev = self.walrus;
        self.walrus = rule;
        let base = StackMark(self.expr_stack.len());
        self.expr_stack.push(ExprCheckWork::RestoreWalrus(prev));
        self.expr_stack.push(ExprCheckWork::Expr(expr));
        self.drain_expr_to(base);
    }

    /// Iteratively validate one annotation expression under PEP 563 walrus rules.
    pub(super) fn check_annotation(&mut self, expr: &'ast Expr) {
        if is_leaf_expr(expr) == Flag::Raised {
            return;
        }
        let base = StackMark(self.expr_stack.len());
        self.expr_stack.push(ExprCheckWork::Annotation(expr));
        self.drain_expr_to(base);
    }

    /// Check function parameters for duplicates and iteratively check defaults/annotations.
    pub(super) fn check_parameters(&mut self, params: &'ast Parameters) {
        let base = StackMark(self.expr_stack.len());
        self.check_and_queue_parameters(params);
        self.drain_expr_to(base);
    }

    /// Check call or class-base arguments for duplicate keyword names and iteratively check values.
    pub(super) fn check_arguments(&mut self, args: &'ast Arguments) {
        let base = StackMark(self.expr_stack.len());
        self.check_and_queue_arguments(args);
        self.drain_expr_to(base);
    }

    /// Drain `self.expr_stack` iteratively down to `base` without any native-stack recursion.
    fn drain_expr_to(&mut self, base: StackMark) {
        while self.expr_stack.len() > base.0 {
            let Some(work) = self.expr_stack.pop() else {
                break;
            };
            match work {
                ExprCheckWork::Expr(expr) => match expr {
                    Expr::Named(named) => self.check_named_expr(named),
                    Expr::Call(call) => {
                        self.check_and_queue_arguments(&call.arguments);
                        self.expr_stack.push(ExprCheckWork::Expr(&call.func));
                    }
                    Expr::Lambda(lam) => {
                        self.expr_stack
                            .push(ExprCheckWork::EnterLambdaBody(&lam.body));
                        if let Some(params) = &lam.parameters {
                            self.check_and_queue_parameters(params);
                        }
                    }
                    Expr::ListComp(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::SetComp(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::Generator(comp) => {
                        self.queue_comprehension(&comp.generators, CompElts::Single(&comp.elt));
                    }
                    Expr::DictComp(comp) => {
                        let elts = match &comp.key {
                            Some(key) => CompElts::KeyValue(key, &comp.value),
                            None => CompElts::Single(&comp.value),
                        };
                        self.queue_comprehension(&comp.generators, elts);
                    }
                    Expr::BoolOp(_)
                    | Expr::BinOp(_)
                    | Expr::UnaryOp(_)
                    | Expr::If(_)
                    | Expr::Dict(_)
                    | Expr::Set(_)
                    | Expr::List(_)
                    | Expr::Tuple(_)
                    | Expr::Await(_)
                    | Expr::Yield(_)
                    | Expr::YieldFrom(_)
                    | Expr::Compare(_)
                    | Expr::Attribute(_)
                    | Expr::Subscript(_)
                    | Expr::Starred(_)
                    | Expr::Slice(_)
                    | Expr::FString(_)
                    | Expr::TString(_) => self.push_compound_expr(expr),
                    Expr::Name(_)
                    | Expr::StringLiteral(_)
                    | Expr::BytesLiteral(_)
                    | Expr::NumberLiteral(_)
                    | Expr::BooleanLiteral(_)
                    | Expr::NoneLiteral(_)
                    | Expr::EllipsisLiteral(_)
                    | Expr::IpyEscapeCommand(_) => {}
                },
                ExprCheckWork::Annotation(expr) => {
                    let rule = match self.annotation_eval {
                        AnnotationEval::Postponed => WalrusRule::Forbidden,
                        AnnotationEval::Eager => self.walrus,
                    };
                    let prev = self.walrus;
                    self.walrus = rule;
                    self.expr_stack.push(ExprCheckWork::RestoreWalrus(prev));
                    self.expr_stack.push(ExprCheckWork::Expr(expr));
                }
                ExprCheckWork::RestoreWalrus(prev) => self.walrus = prev,
                ExprCheckWork::EnterLambdaBody(body) => {
                    let saved = std::mem::replace(&mut self.comp_targets, CompTargetStack::new());
                    self.expr_stack.push(ExprCheckWork::RestoreComps(saved));
                    self.expr_stack.push(ExprCheckWork::Expr(body));
                }
                ExprCheckWork::RestoreComps(saved) => self.comp_targets = saved,
                ExprCheckWork::EnterComp {
                    generators,
                    first,
                    rest,
                    elts,
                } => self.enter_comp(generators, first, rest, elts),
                ExprCheckWork::PopCompTargets => {
                    let popped = self.comp_targets.pop_frame();
                    debug_assert!(
                        popped == Flag::Raised,
                        "matching comprehension target frame"
                    );
                }
                ExprCheckWork::CompClause(comp) => {
                    self.expr_stack
                        .extend(comp.ifs.iter().rev().map(ExprCheckWork::Expr));
                    self.expr_stack.push(ExprCheckWork::Expr(&comp.target));
                    self.expr_stack.push(ExprCheckWork::Expr(&comp.iter));
                }
                ExprCheckWork::Interp(elements) => self.push_interp_elements(elements),
            }
        }
    }

    /// Queue interpolated string elements onto `self.expr_stack` in reverse LIFO order.
    fn push_interp_elements(&mut self, elements: &'ast [InterpolatedStringElement]) {
        for elt in elements.iter().rev() {
            if let InterpolatedStringElement::Interpolation(interp) = elt {
                if let Some(spec) = &interp.format_spec {
                    self.expr_stack.push(ExprCheckWork::Interp(&spec.elements));
                }
                self.expr_stack
                    .push(ExprCheckWork::Expr(&interp.expression));
            }
        }
    }

    /// Validate a call or class-base `Arguments` node for duplicate kwargs and queue child exprs.
    fn check_and_queue_arguments(&mut self, args: &'ast Arguments) {
        let base = self.expr_stack.len();
        for arg in &args.args {
            self.expr_stack.push(ExprCheckWork::Expr(arg));
        }
        let kw_len = args.keywords.len();
        if kw_len <= 1 {
            for kw in &args.keywords {
                self.expr_stack.push(ExprCheckWork::Expr(&kw.value));
            }
        } else if kw_len <= SMALL_IDENT_SCAN_LIMIT {
            let mut seen_small = SmallIdentBuf::new();
            for kw in &args.keywords {
                if let Some(arg_name) = &kw.arg
                    && seen_small.record_duplicate(IdentSlice(arg_name.as_str())) == Flag::Raised
                {
                    self.out.push(symtable_decls::span_of(kw.range()));
                }
                self.expr_stack.push(ExprCheckWork::Expr(&kw.value));
            }
        } else {
            self.ident_seen.clear();
            if self.ident_seen.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.ident_seen.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            for kw in &args.keywords {
                if let Some(arg_name) = &kw.arg {
                    let norm = NormIdent::from_raw(IdentSlice(arg_name.as_str()));
                    if !self.ident_seen.insert(norm) {
                        self.out.push(symtable_decls::span_of(kw.range()));
                    }
                }
                self.expr_stack.push(ExprCheckWork::Expr(&kw.value));
            }
        }
        if let Some(added) = self.expr_stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Check parameters for duplicate names and queue defaults & annotations onto `self.expr_stack`.
    fn check_and_queue_parameters(&mut self, params: &'ast Parameters) {
        let base = self.expr_stack.len();
        if parameter_count(params).0 <= SMALL_IDENT_SCAN_LIMIT {
            let mut seen_small = SmallIdentBuf::new();
            for param in params
                .posonlyargs
                .iter()
                .chain(&params.args)
                .chain(&params.kwonlyargs)
            {
                if seen_small.record_duplicate(IdentSlice(param.parameter.name.as_str()))
                    == Flag::Raised
                {
                    self.out
                        .push(symtable_decls::span_of(param.parameter.name.range()));
                }
                if let Some(ann) = &param.parameter.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
                if let Some(def) = &param.default {
                    self.expr_stack.push(ExprCheckWork::Expr(def));
                }
            }
            if let Some(vararg) = &params.vararg {
                if seen_small.record_duplicate(IdentSlice(vararg.name.as_str())) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(vararg.name.range()));
                }
                if let Some(ann) = &vararg.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
            }
            if let Some(kwarg) = &params.kwarg {
                if seen_small.record_duplicate(IdentSlice(kwarg.name.as_str())) == Flag::Raised {
                    self.out.push(symtable_decls::span_of(kwarg.name.range()));
                }
                if let Some(ann) = &kwarg.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
            }
        } else {
            self.ident_seen.clear();
            if self.ident_seen.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.ident_seen.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            for param in params
                .posonlyargs
                .iter()
                .chain(&params.args)
                .chain(&params.kwonlyargs)
            {
                let norm = NormIdent::from_raw(IdentSlice(param.parameter.name.as_str()));
                if !self.ident_seen.insert(norm) {
                    self.out
                        .push(symtable_decls::span_of(param.parameter.name.range()));
                }
                if let Some(ann) = &param.parameter.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
                if let Some(def) = &param.default {
                    self.expr_stack.push(ExprCheckWork::Expr(def));
                }
            }
            if let Some(vararg) = &params.vararg {
                let norm = NormIdent::from_raw(IdentSlice(vararg.name.as_str()));
                if !self.ident_seen.insert(norm) {
                    self.out.push(symtable_decls::span_of(vararg.name.range()));
                }
                if let Some(ann) = &vararg.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
            }
            if let Some(kwarg) = &params.kwarg {
                let norm = NormIdent::from_raw(IdentSlice(kwarg.name.as_str()));
                if !self.ident_seen.insert(norm) {
                    self.out.push(symtable_decls::span_of(kwarg.name.range()));
                }
                if let Some(ann) = &kwarg.annotation {
                    self.expr_stack.push(ExprCheckWork::Annotation(ann));
                }
            }
        }
        if let Some(added) = self.expr_stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Validate one walrus (`:=`) target against active walrus and comprehension rules.
    fn check_named_expr(&mut self, named: &'ast ExprNamed) {
        if self.walrus == WalrusRule::Forbidden {
            self.out.push(symtable_decls::span_of(named.range()));
        } else if let Expr::Name(target) = named.target.as_ref() {
            let norm = NormIdent::from_raw(IdentSlice(target.id.as_str()));
            if self.comp_targets.has_target(norm.as_slice()) == Flag::Raised {
                self.out.push(symtable_decls::span_of(target.range()));
            }
        } else {
            // Non-identifier walrus targets are already rejected by the parser.
        }
        self.expr_stack.push(ExprCheckWork::Expr(&named.value));
    }

    /// Queue child expressions of non-binding compound expression variants onto `self.expr_stack`.
    fn push_compound_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::BoolOp(op) => self
                .expr_stack
                .extend(op.values.iter().rev().map(ExprCheckWork::Expr)),
            Expr::BinOp(op) => {
                self.expr_stack.push(ExprCheckWork::Expr(&op.right));
                self.expr_stack.push(ExprCheckWork::Expr(&op.left));
            }
            Expr::UnaryOp(op) => self.expr_stack.push(ExprCheckWork::Expr(&op.operand)),
            Expr::If(cond) => {
                self.expr_stack.push(ExprCheckWork::Expr(&cond.orelse));
                self.expr_stack.push(ExprCheckWork::Expr(&cond.body));
                self.expr_stack.push(ExprCheckWork::Expr(&cond.test));
            }
            Expr::Dict(dict) => {
                for item in dict.items.iter().rev() {
                    self.expr_stack.push(ExprCheckWork::Expr(&item.value));
                    if let Some(key) = &item.key {
                        self.expr_stack.push(ExprCheckWork::Expr(key));
                    }
                }
            }
            Expr::Set(set_expr) => self
                .expr_stack
                .extend(set_expr.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::List(list) => self
                .expr_stack
                .extend(list.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Tuple(tup) => self
                .expr_stack
                .extend(tup.elts.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Await(aw) => self.expr_stack.push(ExprCheckWork::Expr(&aw.value)),
            Expr::Yield(y) => {
                if let Some(val) = &y.value {
                    self.expr_stack.push(ExprCheckWork::Expr(val));
                }
            }
            Expr::YieldFrom(yf) => self.expr_stack.push(ExprCheckWork::Expr(&yf.value)),
            Expr::Compare(cmp) => self
                .expr_stack
                .extend(cmp.operands.iter().rev().map(ExprCheckWork::Expr)),
            Expr::Attribute(attr) => self.expr_stack.push(ExprCheckWork::Expr(&attr.value)),
            Expr::Subscript(sub) => {
                self.expr_stack.push(ExprCheckWork::Expr(&sub.slice));
                self.expr_stack.push(ExprCheckWork::Expr(&sub.value));
            }
            Expr::Starred(st) => self.expr_stack.push(ExprCheckWork::Expr(&st.value)),
            Expr::Slice(sl) => {
                if let Some(step) = &sl.step {
                    self.expr_stack.push(ExprCheckWork::Expr(step));
                }
                if let Some(hi) = &sl.upper {
                    self.expr_stack.push(ExprCheckWork::Expr(hi));
                }
                if let Some(lo) = &sl.lower {
                    self.expr_stack.push(ExprCheckWork::Expr(lo));
                }
            }
            Expr::FString(fstr) => {
                let base = self.expr_stack.len();
                for part in &fstr.value {
                    if let FStringPartRef::FString(fs) = part {
                        self.expr_stack.push(ExprCheckWork::Interp(&fs.elements));
                    }
                }
                if let Some(added) = self.expr_stack.get_mut(base..) {
                    added.reverse();
                }
            }
            Expr::TString(tstr) => {
                let base = self.expr_stack.len();
                for ts in &tstr.value {
                    self.expr_stack.push(ExprCheckWork::Interp(&ts.elements));
                }
                if let Some(added) = self.expr_stack.get_mut(base..) {
                    added.reverse();
                }
            }
            Expr::Named(_)
            | Expr::Call(_)
            | Expr::Lambda(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_)
            | Expr::Name(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue a comprehension's first iter and deferred inner frame onto `self.expr_stack`.
    fn queue_comprehension(&mut self, generators: &'ast [Comprehension], elts: CompElts<'ast>) {
        if let Some((first, rest)) = generators.split_first() {
            self.expr_stack.push(ExprCheckWork::EnterComp {
                generators,
                first,
                rest,
                elts,
            });
            self.expr_stack.push(ExprCheckWork::Expr(&first.iter));
        }
    }

    /// Push local comprehension targets onto `self.comp_targets` and queue inner comprehension work.
    fn enter_comp(
        &mut self,
        generators: &'ast [Comprehension],
        first: &'ast Comprehension,
        rest: &'ast [Comprehension],
        elts: CompElts<'ast>,
    ) {
        self.comp_targets.begin_frame();
        for comp in generators {
            self.check_bare_starred(&comp.target);
            self.comp_target_stack.clear();
            if self.comp_target_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.comp_target_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            self.comp_targets
                .record_target_expr(&comp.target, &mut self.comp_target_stack);
        }
        self.expr_stack.push(ExprCheckWork::PopCompTargets);
        let base = self.expr_stack.len();
        self.expr_stack.push(ExprCheckWork::Expr(&first.target));
        for cond in &first.ifs {
            self.expr_stack.push(ExprCheckWork::Expr(cond));
        }
        for comp in rest {
            self.expr_stack.push(ExprCheckWork::CompClause(comp));
        }
        match elts {
            CompElts::Single(elt) => self.expr_stack.push(ExprCheckWork::Expr(elt)),
            CompElts::KeyValue(key, val) => {
                self.expr_stack.push(ExprCheckWork::Expr(key));
                self.expr_stack.push(ExprCheckWork::Expr(val));
            }
        }
        if let Some(added) = self.expr_stack.get_mut(base..) {
            added.reverse();
        }
    }
}

/// Whether `expr` is a leaf node that requires no symtable or walrus checks.
#[inline]
const fn is_leaf_expr(expr: &Expr) -> Flag {
    match expr {
        Expr::Name(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::IpyEscapeCommand(_) => Flag::Raised,
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::Attribute(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_) => Flag::Lowered,
    }
}

/// Count total named parameters declared in `params`.
#[inline]
pub(super) fn parameter_count(params: &Parameters) -> ParamCount {
    ParamCount(
        params
            .posonlyargs
            .len()
            .saturating_add(params.args.len())
            .saturating_add(params.kwonlyargs.len())
            .saturating_add(usize::from(params.vararg.is_some()))
            .saturating_add(usize::from(params.kwarg.is_some())),
    )
}

/// Linear-scan `params` for an identifier matching the NFKC-normalized `target` name.
pub(super) fn params_contain_nfkc(params: &Parameters, target: IdentSlice<'_>) -> Flag {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if symtable_decls::same_nfkc_ident(IdentSlice(param.parameter.name.as_str()), target)
            == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    if let Some(vararg) = &params.vararg
        && symtable_decls::same_nfkc_ident(IdentSlice(vararg.name.as_str()), target) == Flag::Raised
    {
        return Flag::Raised;
    }
    if let Some(kwarg) = &params.kwarg
        && symtable_decls::same_nfkc_ident(IdentSlice(kwarg.name.as_str()), target) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Populate `out` with NFKC-normalized parameter names from `params`.
pub(super) fn collect_param_nfkc_names<'ast>(
    params: &'ast Parameters,
    out: &mut FxHashSet<NormIdent<'ast>>,
) {
    out.extend(
        params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
            .map(|param| NormIdent::from_raw(IdentSlice(param.parameter.name.as_str()))),
    );
    if let Some(vararg) = &params.vararg {
        out.extend(core::iter::once(NormIdent::from_raw(IdentSlice(
            vararg.name.as_str(),
        ))));
    }
    if let Some(kwarg) = &params.kwarg {
        out.extend(core::iter::once(NormIdent::from_raw(IdentSlice(
            kwarg.name.as_str(),
        ))));
    }
}
