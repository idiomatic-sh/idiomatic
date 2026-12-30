//! Live-AST expression purity, canonical `ExpressionKey`, `StaticName`, and numeric literal facts.

use super::super::constants::{LITERAL_FALSE, LITERAL_NULL, LITERAL_TRUE};
use super::super::types::{OxcExpressionEffect, OxcKind, OxcNode, SourceText};
use super::expressions_key::HashTask;
use super::{child_emit, children};
use core::fmt::{Result as FmtResult, Write};
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{ClassElement, Decorator, PropertyKey, UnaryOperator};
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, Offset, SyntaxProperty};

/// Index into `EffectEvaluator::scratch`.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(in super::super) struct ScratchPos(usize);

/// Fixed 32-byte ASCII buffer for stack-allocated `f64` formatting.
struct StackFmtBytes([u8; 32]);

/// Written byte count inside `StackFmtBytes`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StackFmtLen(usize);

/// Numeric floating-point literal value wrapped for typed formatting.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(in super::super) struct NumericFloatValue(pub f64);

/// Terminal vs composite classification inside the single canonical expression-effect evaluator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectClass {
    /// Leaf expression guaranteed free of observable evaluation side effects.
    TerminalPure,
    /// Expression directly triggering observable evaluation side effects.
    TerminalObservable,
    /// Composite expression whose effect depends on child evaluation (memoized in `pure_cache`).
    Composite,
}

/// Classify terminal expression-effect cases in O(1) inside the canonical evaluator.
#[inline]
fn classify_effect(kind: AstKind<'_>) -> EffectClass {
    if matches!(
        kind,
        AstKind::IdentifierReference(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::ThisExpression(_)
            | AstKind::Super(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::Function(_)
            | AstKind::TemplateElement(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::IdentifierName(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::ImportMeta(_)
            | AstKind::NewTarget(_)
    ) {
        EffectClass::TerminalPure
    } else if matches!(
        kind,
        AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::TaggedTemplateExpression(_)
            | AstKind::ImportExpression(_)
    ) || matches!(kind, AstKind::UnaryExpression(expr) if expr.operator == UnaryOperator::Delete)
    {
        EffectClass::TerminalObservable
    } else {
        EffectClass::Composite
    }
}

/// Upper bound on retained `EffectTask` stack capacity across calls.
const EFFECT_STACK_RETAIN_CAP: usize = 256_usize;

/// Explicit stack frame for iterative memoized `expression_effect` evaluation.
pub(in super::super) enum EffectTask<'ast> {
    /// Evaluate a native `AstKind`.
    Kind(AstKind<'ast>),
    /// Evaluate an `OxcNode` (native or synthetic).
    Node(OxcNode<'ast>),
    /// Remaining decorators slice evaluated left-to-right.
    Decorators(&'ast [Decorator<'ast>]),
    /// Remaining class body elements evaluated left-to-right.
    ClassElements(&'ast [ClassElement<'ast>]),
    /// Remaining children stored in `scratch[start..end]`, starting at `cursor`.
    ScratchRange {
        /// Base offset to truncate `scratch` back to once finished.
        start: ScratchPos,
        /// Next child index in `scratch` to evaluate.
        cursor: ScratchPos,
        /// Exclusive end offset in `scratch`.
        end: ScratchPos,
    },
    /// All children of composite node `Address` completed pure; record `Pure` in cache.
    FinishComposite(Address),
}

/// Bundled mutable memoization cache and child scratch buffers for expression fact evaluation.
pub(in super::super) struct ExprEvalBuffers<'a, 'ast> {
    /// Memoized per-node expression effect verdicts.
    pub(in super::super) pure_cache: &'a mut FxHashMap<Address, OxcExpressionEffect>,
    /// Reusable child-enumeration scratch buffer.
    pub(in super::super) scratch: &'a mut Vec<OxcNode<'ast>>,
    /// Reusable explicit worklist stack for `expression_effect`.
    pub(in super::super) effect_stack: &'a mut Vec<EffectTask<'ast>>,
    /// Reusable explicit worklist stack for `expression_key`.
    pub(in super::super) key_stack: &'a mut Vec<HashTask<'ast>>,
}

/// Outcome of stepping one native `AstKind` inside `expression_effect`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectStep {
    /// Continue draining the iterative worklist stack.
    Continue,
    /// An observable side effect was encountered; short-circuit the worklist.
    Observable,
}

/// Cohesive iterative evaluator for `OxcExpressionEffect` over a live Oxc AST node.
struct EffectEvaluator<'a, 'ast> {
    /// Source byte length for child-enumeration span checks.
    len: Offset,
    /// Memoized per-node expression effect verdicts.
    pure_cache: &'a mut FxHashMap<Address, OxcExpressionEffect>,
    /// Reusable child-enumeration scratch buffer.
    scratch: &'a mut Vec<OxcNode<'ast>>,
    /// Explicit iterative worklist stack.
    stack: &'a mut Vec<EffectTask<'ast>>,
}

impl<'ast> EffectEvaluator<'_, 'ast> {
    /// Push a computed `PropertyKey` expression onto `self.stack`.
    fn push_property_key_effect(&mut self, key: &'ast PropertyKey<'ast>) {
        if matches!(
            key,
            PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_)
        ) {
            return;
        }
        if let Some(expr) = key.as_expression() {
            self.stack.push(EffectTask::Kind(AstKind::from_expression(
                expr.without_parentheses(),
            )));
        }
    }

    /// Push one `ClassElement`'s effectful subexpressions onto `self.stack` in evaluation order.
    fn push_class_element_effect(&mut self, elem: &'ast ClassElement<'ast>) {
        match elem {
            ClassElement::StaticBlock(block) => {
                self.stack
                    .push(EffectTask::Kind(AstKind::StaticBlock(block)));
            }
            ClassElement::MethodDefinition(method) => {
                if method.computed {
                    self.push_property_key_effect(&method.key);
                }
                if !method.decorators.is_empty() {
                    self.stack.push(EffectTask::Decorators(&method.decorators));
                }
            }
            ClassElement::PropertyDefinition(prop) => {
                if prop.r#static
                    && let Some(val) = &prop.value
                {
                    self.stack.push(EffectTask::Kind(AstKind::from_expression(
                        val.without_parentheses(),
                    )));
                }
                if prop.computed {
                    self.push_property_key_effect(&prop.key);
                }
                if !prop.decorators.is_empty() {
                    self.stack.push(EffectTask::Decorators(&prop.decorators));
                }
            }
            ClassElement::AccessorProperty(prop) => {
                if prop.r#static
                    && let Some(val) = &prop.value
                {
                    self.stack.push(EffectTask::Kind(AstKind::from_expression(
                        val.without_parentheses(),
                    )));
                }
                if prop.computed {
                    self.push_property_key_effect(&prop.key);
                }
                if !prop.decorators.is_empty() {
                    self.stack.push(EffectTask::Decorators(&prop.decorators));
                }
            }
            ClassElement::TSIndexSignature(_) => {}
        }
    }

    /// Evaluate one native `AstKind` step, pushing composite children onto `self.stack`.
    fn step_effect_kind(&mut self, kind: AstKind<'ast>) -> EffectStep {
        match classify_effect(kind) {
            EffectClass::TerminalPure => return EffectStep::Continue,
            EffectClass::TerminalObservable => return EffectStep::Observable,
            EffectClass::Composite => {}
        }
        let addr = kind.address();
        if let Some(&cached) = self.pure_cache.get(&addr) {
            return if cached == OxcExpressionEffect::Observable {
                EffectStep::Observable
            } else {
                EffectStep::Continue
            };
        }
        self.stack.push(EffectTask::FinishComposite(addr));
        if let AstKind::Class(class) = kind {
            if !class.body.body.is_empty() {
                self.stack.push(EffectTask::ClassElements(&class.body.body));
            }
            if let Some(super_class) = &class.super_class {
                self.stack.push(EffectTask::Kind(AstKind::from_expression(
                    super_class.without_parentheses(),
                )));
            }
            if !class.decorators.is_empty() {
                self.stack.push(EffectTask::Decorators(&class.decorators));
            }
        } else if let AstKind::ParenthesizedExpression(paren) = kind {
            let expr = paren.expression.without_parentheses();
            self.stack
                .push(EffectTask::Kind(AstKind::from_expression(expr)));
        } else {
            let start = self.scratch.len();
            children::push_children(child_emit::wrap_ast_node(kind), self.len, self.scratch);
            let end = self.scratch.len();
            if start < end {
                self.stack.push(EffectTask::ScratchRange {
                    start: ScratchPos(start),
                    cursor: ScratchPos(start),
                    end: ScratchPos(end),
                });
            }
        }
        EffectStep::Continue
    }
}

/// Single canonical iterative memoized `OxcExpressionEffect` evaluator over a live Oxc AST node.
pub(in super::super) fn expression_effect<'ast>(
    root_kind: AstKind<'ast>,
    len: Offset,
    buffers: &mut ExprEvalBuffers<'_, 'ast>,
) -> OxcExpressionEffect {
    match classify_effect(root_kind) {
        EffectClass::TerminalPure => return OxcExpressionEffect::Pure,
        EffectClass::TerminalObservable => return OxcExpressionEffect::Observable,
        EffectClass::Composite => {}
    }
    if let Some(&cached) = buffers.pure_cache.get(&root_kind.address()) {
        return cached;
    }
    let initial_scratch = buffers.scratch.len();
    buffers.effect_stack.clear();
    if buffers.effect_stack.capacity() > EFFECT_STACK_RETAIN_CAP {
        buffers.effect_stack.shrink_to(EFFECT_STACK_RETAIN_CAP);
    }
    let mut eval = EffectEvaluator {
        len,
        pure_cache: buffers.pure_cache,
        scratch: buffers.scratch,
        stack: buffers.effect_stack,
    };
    eval.stack.push(EffectTask::Kind(root_kind));
    let mut outcome = EffectStep::Continue;
    while let Some(task) = eval.stack.pop() {
        match task {
            EffectTask::FinishComposite(addr) => {
                eval.pure_cache.extend([(addr, OxcExpressionEffect::Pure)]);
            }
            EffectTask::Decorators(decs) => {
                if let Some((first, rest)) = decs.split_first() {
                    if !rest.is_empty() {
                        eval.stack.push(EffectTask::Decorators(rest));
                    }
                    eval.stack.push(EffectTask::Kind(AstKind::Decorator(first)));
                }
            }
            EffectTask::ClassElements(elems) => {
                if let Some((first, rest)) = elems.split_first() {
                    if !rest.is_empty() {
                        eval.stack.push(EffectTask::ClassElements(rest));
                    }
                    eval.push_class_element_effect(first);
                }
            }
            EffectTask::ScratchRange { start, cursor, end } => {
                if cursor.0 < end.0 {
                    if let Some(&child) = eval.scratch.get(cursor.0) {
                        eval.stack.push(EffectTask::ScratchRange {
                            start,
                            cursor: ScratchPos(cursor.0 + 1),
                            end,
                        });
                        eval.stack.push(EffectTask::Node(child));
                    } else {
                        eval.scratch.truncate(start.0);
                    }
                } else {
                    eval.scratch.truncate(start.0);
                }
            }
            EffectTask::Node(node) => {
                if let OxcKind::Native(native) = node.kind {
                    eval.stack.push(EffectTask::Kind(native));
                } else {
                    let start = eval.scratch.len();
                    children::push_children(node, eval.len, eval.scratch);
                    let end = eval.scratch.len();
                    if start < end {
                        eval.stack.push(EffectTask::ScratchRange {
                            start: ScratchPos(start),
                            cursor: ScratchPos(start),
                            end: ScratchPos(end),
                        });
                    }
                }
            }
            EffectTask::Kind(kind) => {
                if eval.step_effect_kind(kind) == EffectStep::Observable {
                    outcome = EffectStep::Observable;
                    break;
                }
            }
        }
    }
    if outcome == EffectStep::Observable {
        eval.scratch.truncate(initial_scratch);
        for task in eval.stack.drain(..) {
            if let EffectTask::FinishComposite(addr) = task {
                eval.pure_cache
                    .extend([(addr, OxcExpressionEffect::Observable)]);
            }
        }
        return OxcExpressionEffect::Observable;
    }
    OxcExpressionEffect::Pure
}

/// Fixed-capacity stack UTF-8 formatter avoiding heap allocation for `i64`-bounded `f64` checks.
struct StackFmtBuf {
    /// Inline ASCII byte storage.
    bytes: StackFmtBytes,
    /// Number of written bytes.
    len: StackFmtLen,
    /// Raised if formatted output exceeded `32` bytes.
    overflow: Flag,
}

impl Write for StackFmtBuf {
    fn write_str(&mut self, s: &str) -> FmtResult {
        let raw = s.as_bytes();
        let next = self.len.0.saturating_add(raw.len());
        if let Some(dest) = self.bytes.0.get_mut(self.len.0..next) {
            dest.copy_from_slice(raw);
            self.len = StackFmtLen(next);
        } else {
            self.overflow = Flag::Raised;
        }
        Ok(())
    }
}

/// Parse an `f64` literal's exact Display string as `i64` without heap allocation.
fn parse_f64_display_i64(value: NumericFloatValue) -> SyntaxValue {
    if !value.0.is_finite() || value.0.fract() != 0.0_f64 {
        return SyntaxValue::Absent;
    }
    let mut buf = StackFmtBuf {
        bytes: StackFmtBytes([0_u8; 32]),
        len: StackFmtLen(0_usize),
        overflow: Flag::Lowered,
    };
    if write!(buf, "{}", value.0).is_err() || buf.overflow == Flag::Raised {
        return SyntaxValue::Absent;
    }
    let Some(slice) = buf.bytes.0.get(..buf.len.0) else {
        return SyntaxValue::Absent;
    };
    let Ok(digits) = core::str::from_utf8(slice) else {
        return SyntaxValue::Absent;
    };
    match digits.parse::<i64>() {
        Ok(val) => SyntaxValue::Number(val.into()),
        Err(_) => SyntaxValue::Absent,
    }
}

/// Answer `StaticName` and non-exact `Numeric*` facts directly from a live AST node.
pub(in super::super) fn literal_or_name_fact(
    source: SourceText<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
) -> SyntaxValue {
    let raw = SourceText(kind.span().source_text(source.0));
    if property == SyntaxProperty::StaticName {
        return static_name_fact(kind, source, raw);
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    NumberBase::Decimal | NumberBase::Float => 10_i64,
                    NumberBase::Binary => 2_i64,
                    NumberBase::Octal => 8_i64,
                    NumberBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            parse_f64_display_i64(NumericFloatValue(lit.value))
        } else {
            SyntaxValue::Absent
        };
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    BigintBase::Decimal => 10_i64,
                    BigintBase::Binary => 2_i64,
                    BigintBase::Octal => 8_i64,
                    BigintBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            lit.value
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()))
        } else {
            SyntaxValue::Absent
        };
    }
    SyntaxValue::Absent
}

/// Outcome of resolving `StaticName` before optional `f64` scratch formatting.
pub(in super::super) enum StaticNameLookup<'a> {
    /// Node does not carry a static name text value.
    Absent,
    /// Borrowed UTF-8 text directly from the source, arena, or static constant.
    Borrowed(SourceText<'a>),
    /// Node carries an `f64` numeric static name requiring caller scratch formatting.
    Numeric(NumericFloatValue),
}

/// Resolve `StaticName` as borrowed UTF-8 text without heap allocation on common AST kinds.
#[inline]
pub(in super::super) fn lookup_static_name<'a>(
    kind: AstKind<'a>,
    source: SourceText<'a>,
) -> StaticNameLookup<'a> {
    if let AstKind::IdentifierName(ident) = kind {
        return StaticNameLookup::Borrowed(SourceText(ident.name.as_str()));
    }
    if let AstKind::IdentifierReference(ident) = kind {
        return StaticNameLookup::Borrowed(SourceText(ident.name.as_str()));
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        return StaticNameLookup::Borrowed(SourceText(ident.name.as_str()));
    }
    if let AstKind::LabelIdentifier(ident) = kind {
        return StaticNameLookup::Borrowed(SourceText(ident.name.as_str()));
    }
    if let AstKind::StringLiteral(lit) = kind {
        return StaticNameLookup::Borrowed(SourceText(lit.value.as_str()));
    }
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, PropertyKey::Identifier(_)) {
            return StaticNameLookup::Absent;
        }
        if let PropertyKey::StaticIdentifier(id) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(id.name.as_str()));
        }
        if let PropertyKey::StringLiteral(lit) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(lit.value.as_str()));
        }
        if let PropertyKey::BigIntLiteral(lit) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(lit.value.as_str()));
        }
        if let PropertyKey::BooleanLiteral(lit) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(if lit.value {
                LITERAL_TRUE
            } else {
                LITERAL_FALSE
            }));
        }
        if let PropertyKey::NullLiteral(_) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(LITERAL_NULL));
        }
        if let PropertyKey::RegExpLiteral(re) = &prop.key {
            return StaticNameLookup::Borrowed(SourceText(re.span.source_text(source.0)));
        }
        if let PropertyKey::TemplateLiteral(tpl) = &prop.key
            && tpl.is_no_substitution_template()
        {
            return tpl
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map_or(StaticNameLookup::Absent, |cooked| {
                    StaticNameLookup::Borrowed(SourceText(cooked.as_str()))
                });
        }
        if let PropertyKey::NumericLiteral(lit) = &prop.key {
            return StaticNameLookup::Numeric(NumericFloatValue(lit.value));
        }
        return StaticNameLookup::Absent;
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return StaticNameLookup::Borrowed(SourceText(lit.value.as_str()));
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_) | AstKind::NullLiteral(_) | AstKind::RegExpLiteral(_)
    ) {
        return StaticNameLookup::Borrowed(SourceText(kind.span().source_text(source.0)));
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
    {
        return tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .map_or(StaticNameLookup::Absent, |val| {
                StaticNameLookup::Borrowed(SourceText(val.as_str()))
            });
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return StaticNameLookup::Numeric(NumericFloatValue(lit.value));
    }
    StaticNameLookup::Absent
}

/// Answer `StaticName` directly from a live `AstKind`.
fn static_name_fact(kind: AstKind<'_>, source: SourceText<'_>, raw: SourceText<'_>) -> SyntaxValue {
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, PropertyKey::Identifier(_)) {
            return SyntaxValue::Absent;
        }
        if let PropertyKey::StaticIdentifier(id) = &prop.key {
            return SyntaxValue::Text(id.name.as_str().into());
        }
        if let PropertyKey::StringLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::NumericLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.to_string().into());
        }
        if let PropertyKey::BigIntLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::BooleanLiteral(lit) = &prop.key {
            return SyntaxValue::Text(
                if lit.value {
                    LITERAL_TRUE
                } else {
                    LITERAL_FALSE
                }
                .into(),
            );
        }
        if let PropertyKey::NullLiteral(_) = &prop.key {
            return SyntaxValue::Text(LITERAL_NULL.into());
        }
        if let PropertyKey::RegExpLiteral(re) = &prop.key {
            return SyntaxValue::Text(re.span.source_text(source.0).into());
        }
        if let PropertyKey::TemplateLiteral(tpl) = &prop.key
            && tpl.is_no_substitution_template()
        {
            return tpl
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map_or(SyntaxValue::Absent, |cooked| {
                    SyntaxValue::Text(cooked.as_str().into())
                });
        }
        return SyntaxValue::Absent;
    }
    if let AstKind::IdentifierName(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::IdentifierReference(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::LabelIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.to_string().into());
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_) | AstKind::NullLiteral(_) | AstKind::RegExpLiteral(_)
    ) {
        return SyntaxValue::Text(raw.0.into());
    }
    if let AstKind::StringLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
    {
        return tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .map_or(SyntaxValue::Absent, |val| {
                SyntaxValue::Text(val.as_str().into())
            });
    }
    SyntaxValue::Absent
}
