//! Iterative, inline-stack-backed Python expression-purity checker (`SyntaxProperty::ExpressionPure`).

use super::super::types::FactMiss;
use ruff_python_ast::{
    AnyNodeRef, Comprehension, Expr, ExprRef, FStringPartRef, InterpolatedStringElement,
};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Inline worklist capacity covering typical Python expressions with zero heap allocations.
const INLINE_WORK_CAP: usize = 16;

/// Count of active items stored inline inside [`PurityStack`].
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StackDepth(usize);

/// Worklist item for iterative expression-purity traversal.
#[derive(Clone, Copy)]
enum PurityWork<'a> {
    /// Inspect one expression subtree.
    Expr(ExprRef<'a>),
    /// Queue a slice of child expressions (such as comprehension guard predicates).
    ExprSlice(&'a [Expr]),
    /// Inspect interpolated string elements and nested format specs.
    Interp(&'a [InterpolatedStringElement]),
}

/// Closed pop outcome for [`PurityStack`].
enum NextPurity<'a> {
    /// Worklist is exhausted.
    Done,
    /// Next pending work item.
    Item(PurityWork<'a>),
}

/// Stack-backed worklist avoiding heap allocation for expressions within [`INLINE_WORK_CAP`].
struct PurityStack<'a> {
    /// Inline fixed-size stack slots initialized without `unsafe` or `Option`.
    inline: [PurityWork<'a>; INLINE_WORK_CAP],
    /// Number of active items in `inline`.
    inline_len: StackDepth,
    /// Spillover heap stack used only when active depth exceeds [`INLINE_WORK_CAP`].
    spill: Vec<PurityWork<'a>>,
}

impl<'a> PurityStack<'a> {
    /// Construct a worklist seeded with `root` at zero heap cost.
    #[inline]
    const fn new(root: ExprRef<'a>) -> Self {
        Self {
            inline: [PurityWork::Expr(root); INLINE_WORK_CAP],
            inline_len: StackDepth(1_usize),
            spill: Vec::new(),
        }
    }

    /// Push one pending work item onto the inline array or spillover vector.
    #[inline]
    fn push(&mut self, item: PurityWork<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = item;
            self.inline_len = StackDepth(self.inline_len.0 + 1_usize);
        } else {
            self.spill.push(item);
        }
    }

    /// Pop the next pending work item in LIFO order.
    #[inline]
    fn pop(&mut self) -> NextPurity<'a> {
        if let Some(item) = self.spill.pop() {
            return NextPurity::Item(item);
        }
        let Some(prev) = self.inline_len.0.checked_sub(1_usize) else {
            return NextPurity::Done;
        };
        self.inline_len = StackDepth(prev);
        match self.inline.get(prev).copied() {
            Some(item) => NextPurity::Item(item),
            None => NextPurity::Done,
        }
    }
}

/// Iterative expression-purity checker owning its inline-first traversal worklist.
struct PurityWalker<'a> {
    /// Pending sub-expressions and interpolated string element slices.
    stack: PurityStack<'a>,
}

impl<'a> PurityWalker<'a> {
    /// Queue comprehension body and generator clause sub-expressions.
    fn push_comp_node(&mut self, expr: ExprRef<'a>) {
        let clauses: &[Comprehension] = if let ExprRef::ListComp(item) = expr {
            self.stack
                .push(PurityWork::Expr(ExprRef::from(item.elt.as_ref())));
            &item.generators
        } else if let ExprRef::SetComp(item) = expr {
            self.stack
                .push(PurityWork::Expr(ExprRef::from(item.elt.as_ref())));
            &item.generators
        } else if let ExprRef::Generator(item) = expr {
            self.stack
                .push(PurityWork::Expr(ExprRef::from(item.elt.as_ref())));
            &item.generators
        } else if let ExprRef::DictComp(item) = expr {
            if let Some(key) = &item.key {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(key.as_ref())));
            }
            self.stack
                .push(PurityWork::Expr(ExprRef::from(item.value.as_ref())));
            &item.generators
        } else {
            return;
        };
        for clause in clauses {
            self.stack
                .push(PurityWork::Expr(ExprRef::from(&clause.target)));
            self.stack
                .push(PurityWork::Expr(ExprRef::from(&clause.iter)));
            if !clause.ifs.is_empty() {
                self.stack.push(PurityWork::ExprSlice(&clause.ifs));
            }
        }
    }

    /// Queue a slice of child expressions onto the traversal stack.
    fn push_expr_slice(&mut self, exprs: &'a [Expr]) {
        for expr in exprs {
            self.stack.push(PurityWork::Expr(ExprRef::from(expr)));
        }
    }

    /// Queue child expressions for scalar-nesting, sequence, operator, and lambda nodes.
    fn push_simple(&mut self, expr: ExprRef<'a>) {
        match expr {
            ExprRef::Lambda(lam) => {
                if let Some(params) = &lam.parameters {
                    for default in params
                        .posonlyargs
                        .iter()
                        .chain(&params.args)
                        .chain(&params.kwonlyargs)
                        .filter_map(|param| param.default.as_deref())
                    {
                        self.stack.push(PurityWork::Expr(ExprRef::from(default)));
                    }
                }
            }
            ExprRef::BoolOp(item) => {
                for val in &item.values {
                    self.stack.push(PurityWork::Expr(ExprRef::from(val)));
                }
            }
            ExprRef::BinOp(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.left.as_ref())));
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.right.as_ref())));
            }
            ExprRef::UnaryOp(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.operand.as_ref())));
            }
            ExprRef::If(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.test.as_ref())));
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.body.as_ref())));
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.orelse.as_ref())));
            }
            ExprRef::Set(item) => {
                for elt in &item.elts {
                    self.stack.push(PurityWork::Expr(ExprRef::from(elt)));
                }
            }
            ExprRef::List(item) => {
                for elt in &item.elts {
                    self.stack.push(PurityWork::Expr(ExprRef::from(elt)));
                }
            }
            ExprRef::Tuple(item) => {
                for elt in &item.elts {
                    self.stack.push(PurityWork::Expr(ExprRef::from(elt)));
                }
            }
            ExprRef::Compare(item) => {
                for op in &item.operands {
                    self.stack.push(PurityWork::Expr(ExprRef::from(op)));
                }
            }
            ExprRef::Attribute(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.value.as_ref())));
            }
            ExprRef::Subscript(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.value.as_ref())));
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.slice.as_ref())));
            }
            ExprRef::Starred(item) => {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(item.value.as_ref())));
            }
            ExprRef::Call(_)
            | ExprRef::Await(_)
            | ExprRef::Yield(_)
            | ExprRef::YieldFrom(_)
            | ExprRef::Named(_)
            | ExprRef::ListComp(_)
            | ExprRef::SetComp(_)
            | ExprRef::Generator(_)
            | ExprRef::DictComp(_)
            | ExprRef::Dict(_)
            | ExprRef::Slice(_)
            | ExprRef::FString(_)
            | ExprRef::TString(_)
            | ExprRef::StringLiteral(_)
            | ExprRef::BytesLiteral(_)
            | ExprRef::NumberLiteral(_)
            | ExprRef::BooleanLiteral(_)
            | ExprRef::NoneLiteral(_)
            | ExprRef::EllipsisLiteral(_)
            | ExprRef::Name(_)
            | ExprRef::IpyEscapeCommand(_) => {}
        }
    }

    /// Queue compound collection, slice, and interpolated-string sub-expressions.
    fn push_compound(&mut self, expr: ExprRef<'a>) {
        if let ExprRef::Dict(node) = expr {
            for item in &node.items {
                if let Some(key) = &item.key {
                    self.stack.push(PurityWork::Expr(ExprRef::from(key)));
                }
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(&item.value)));
            }
        } else if let ExprRef::Slice(node) = expr {
            if let Some(lower) = &node.lower {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(lower.as_ref())));
            }
            if let Some(upper) = &node.upper {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(upper.as_ref())));
            }
            if let Some(step) = &node.step {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(step.as_ref())));
            }
        } else if let ExprRef::FString(node) = expr {
            for part in &node.value {
                if let FStringPartRef::FString(fstr) = part {
                    self.stack.push(PurityWork::Interp(&fstr.elements));
                }
            }
        } else if let ExprRef::TString(node) = expr {
            for tstr in &node.value {
                self.stack.push(PurityWork::Interp(&tstr.elements));
            }
        } else {
            // Other expression variants are handled directly in `expression_pure`.
        }
    }

    /// Queue interpolated string elements.
    fn push_interp(&mut self, elements: &'a [InterpolatedStringElement]) {
        for element in elements {
            if let InterpolatedStringElement::Interpolation(interp) = element {
                self.stack
                    .push(PurityWork::Expr(ExprRef::from(interp.expression.as_ref())));
                if let Some(spec) = &interp.format_spec {
                    self.stack.push(PurityWork::Interp(&spec.elements));
                }
            }
        }
    }
}

/// Pure-expression predicate over Python `Expr` nodes with zero heap allocations in steady state.
///
/// Evaluating a `lambda` creates a function object without executing its body; only default
/// parameter values are evaluated at creation time.
pub(super) fn expression_pure(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut root = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    loop {
        if let ExprRef::Attribute(item) = root {
            root = ExprRef::from(item.value.as_ref());
        } else if let ExprRef::UnaryOp(item) = root {
            root = ExprRef::from(item.operand.as_ref());
        } else if let ExprRef::Starred(item) = root {
            root = ExprRef::from(item.value.as_ref());
        } else {
            break;
        }
    }
    if matches!(
        root,
        ExprRef::Call(_)
            | ExprRef::Await(_)
            | ExprRef::Yield(_)
            | ExprRef::YieldFrom(_)
            | ExprRef::Named(_)
    ) {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    if matches!(
        root,
        ExprRef::StringLiteral(_)
            | ExprRef::BytesLiteral(_)
            | ExprRef::NumberLiteral(_)
            | ExprRef::BooleanLiteral(_)
            | ExprRef::NoneLiteral(_)
            | ExprRef::EllipsisLiteral(_)
            | ExprRef::Name(_)
            | ExprRef::IpyEscapeCommand(_)
    ) {
        return Ok(SyntaxValue::Number(1_i64.into()));
    }
    let mut walker = PurityWalker {
        stack: PurityStack::new(root),
    };
    while let NextPurity::Item(work) = walker.stack.pop() {
        let expr = match work {
            PurityWork::Expr(expr) => expr,
            PurityWork::ExprSlice(exprs) => {
                walker.push_expr_slice(exprs);
                continue;
            }
            PurityWork::Interp(elements) => {
                walker.push_interp(elements);
                continue;
            }
        };
        match expr {
            ExprRef::Call(_)
            | ExprRef::Await(_)
            | ExprRef::Yield(_)
            | ExprRef::YieldFrom(_)
            | ExprRef::Named(_) => return Ok(SyntaxValue::Number(0_i64.into())),
            ExprRef::ListComp(_)
            | ExprRef::SetComp(_)
            | ExprRef::Generator(_)
            | ExprRef::DictComp(_) => walker.push_comp_node(expr),
            ExprRef::Dict(_) | ExprRef::Slice(_) | ExprRef::FString(_) | ExprRef::TString(_) => {
                walker.push_compound(expr);
            }
            ExprRef::Lambda(_)
            | ExprRef::BoolOp(_)
            | ExprRef::BinOp(_)
            | ExprRef::UnaryOp(_)
            | ExprRef::If(_)
            | ExprRef::Set(_)
            | ExprRef::List(_)
            | ExprRef::Tuple(_)
            | ExprRef::Compare(_)
            | ExprRef::Attribute(_)
            | ExprRef::Subscript(_)
            | ExprRef::Starred(_) => walker.push_simple(expr),
            ExprRef::StringLiteral(_)
            | ExprRef::BytesLiteral(_)
            | ExprRef::NumberLiteral(_)
            | ExprRef::BooleanLiteral(_)
            | ExprRef::NoneLiteral(_)
            | ExprRef::EllipsisLiteral(_)
            | ExprRef::Name(_)
            | ExprRef::IpyEscapeCommand(_) => {}
        }
    }
    Ok(SyntaxValue::Number(1_i64.into()))
}
