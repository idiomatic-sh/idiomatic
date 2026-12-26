//! Node-local Python language facts (names, strings, numbers, and purity).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, NEG_BIGINT_PREFIX, OCT_LOWER, OCT_UPPER,
};
use super::super::schemas;
use super::super::types::{FactMiss, SourceText};
use super::expr_key;
use core::fmt::Write as _;
use ruff_python_ast::{
    AnyNodeRef, Comprehension, Expr, ExprRef, FStringPartRef, InterpolatedStringElement,
    NodeKind as RuffNode, Number, UnaryOp,
};
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, SyntaxProperty};

/// Resolve a node-local Python language fact directly from `AnyNodeRef`.
pub(in super::super) fn node_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => Ok(static_name(node).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(string_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericOrder => {
            Ok(numeric_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => Ok(expression_pure(node).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
    }
}

/// Static identifier name carried directly by a Python AST node (PEP 3131 NFKC normalized).
fn static_name(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let text = if let AnyNodeRef::ExprName(expr) = node {
        expr.id.as_str()
    } else if let AnyNodeRef::Identifier(ident) = node {
        ident.as_str()
    } else if let AnyNodeRef::ExprAttribute(attr) = node {
        attr.attr.as_str()
    } else if let AnyNodeRef::StmtFunctionDef(func) = node {
        func.name.as_str()
    } else if let AnyNodeRef::StmtClassDef(cls) = node {
        cls.name.as_str()
    } else if let AnyNodeRef::Parameter(param) = node {
        param.name.as_str()
    } else if let AnyNodeRef::Alias(alias) = node {
        alias.name.as_str()
    } else if let AnyNodeRef::Keyword(kw) = node {
        kw.arg.as_ref().ok_or(FactMiss::Inapplicable)?.as_str()
    } else {
        return Err(FactMiss::Inapplicable);
    };
    let norm = schemas::nfkc_ident(text);
    Ok(SyntaxValue::Text(norm.as_ref().into()))
}

/// Decoded, raw, or escaped string facts for Python string literals.
fn string_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (decoded, is_raw, raw_slice) = if let AnyNodeRef::ExprStringLiteral(expr) = node {
        let start = usize::from(expr.range().start());
        let end = usize::from(expr.range().end());
        let is_raw = expr.value.iter().all(|part| part.flags.prefix().is_raw());
        (
            expr.value.to_str().to_owned(),
            is_raw,
            source.0.get(start..end).unwrap_or_default(),
        )
    } else if let AnyNodeRef::StringLiteral(part) = node {
        let start = usize::from(part.range().start());
        let end = usize::from(part.range().end());
        (
            part.value.to_string(),
            part.flags.prefix().is_raw(),
            source.0.get(start..end).unwrap_or_default(),
        )
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = node {
        let start = usize::from(expr.range().start());
        let end = usize::from(expr.range().end());
        let is_raw = expr.value.iter().all(|part| part.flags.prefix().is_raw());
        let decoded: String = expr.value.bytes().map(char::from).collect();
        (
            decoded,
            is_raw,
            source.0.get(start..end).unwrap_or_default(),
        )
    } else if let AnyNodeRef::BytesLiteral(part) = node {
        let start = usize::from(part.range().start());
        let end = usize::from(part.range().end());
        let decoded: String = part.value.iter().copied().map(char::from).collect();
        (
            decoded,
            part.flags.prefix().is_raw(),
            source.0.get(start..end).unwrap_or_default(),
        )
    } else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringDecoded {
        Ok(SyntaxValue::Text(decoded.into()))
    } else if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(i64::from(is_raw).into()))
    } else if property == SyntaxProperty::StringEscaped {
        Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw_slice.contains('\\')).into(),
        ))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Numeric literal facts for Python integer and float literals.
fn numeric_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_fact(node);
    }
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let start = usize::from(lit.range().start());
    let end = usize::from(lit.range().end());
    let raw = source.0.get(start..end).unwrap_or_default();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(matches!(lit.value, Number::Float(_))).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with(HEX_LOWER) || raw.starts_with(HEX_UPPER) {
            16_i64
        } else if raw.starts_with(OCT_LOWER) || raw.starts_with(OCT_UPPER) {
            8_i64
        } else if raw.starts_with(BIN_LOWER) || raw.starts_with(BIN_UPPER) {
            2_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Number::Int(int) = &lit.value else {
            return Err(FactMiss::Inapplicable);
        };
        let value = int.as_i64().ok_or(FactMiss::Overflow)?;
        return Ok(SyntaxValue::Number(value.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Encode a parsed Ruff `Number` with sign `neg` into a lexicographically sortable order key.
fn encode_numeric_order(number: &Number, neg: Flag) -> Result<SyntaxValue, FactMiss> {
    let is_neg = neg == Flag::Raised;
    match number {
        Number::Int(int) => {
            if let Some(value) = int.as_u64() {
                let magnitude = u128::from(value);
                let (tag, bits) = if is_neg && magnitude > 0 {
                    ('0', !magnitude)
                } else {
                    ('1', magnitude)
                };
                return Ok(SyntaxValue::Text(format!("i{tag}{bits:032x}").into()));
            }
            let digits = int.to_string();
            let len = match u32::try_from(digits.len()) {
                Ok(count) => count,
                Err(err) => {
                    debug_assert!(
                        !err.to_string().is_empty(),
                        "integer conversion error must carry a diagnostic"
                    );
                    return Err(FactMiss::Overflow);
                }
            };
            let encoded = if is_neg {
                let inv_len = !len;
                let mut comp = String::with_capacity(digits.len() + 10);
                comp.push_str(NEG_BIGINT_PREFIX);
                if write!(comp, "{inv_len:08x}").is_err() {
                    return Err(FactMiss::Overflow);
                }
                for byte in digits.bytes() {
                    comp.push(char::from(b'9'.saturating_sub(byte.saturating_sub(b'0'))));
                }
                comp
            } else {
                format!("i2{len:08x}{digits}")
            };
            Ok(SyntaxValue::Text(encoded.into()))
        }
        Number::Float(float_val) => {
            if float_val.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            let signed = if is_neg { -*float_val } else { *float_val };
            let normalized = if signed == 0.0 { 0.0_f64 } else { signed };
            let bits = normalized.to_bits();
            let ordered = if (bits & (1_u64 << 63)) != 0 {
                !bits
            } else {
                bits ^ (1_u64 << 63)
            };
            Ok(SyntaxValue::Text(format!("f{ordered:016x}").into()))
        }
        Number::Complex { .. } => Err(FactMiss::Inapplicable),
    }
}

/// Lexicographically sortable numeric order key for Python integer/float literals (with optional unary signs).
fn numeric_order_fact(mut node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut neg = Flag::Lowered;
    loop {
        if let AnyNodeRef::ExprUnaryOp(unary) = node {
            match unary.op {
                UnaryOp::USub => {
                    neg = if neg == Flag::Raised {
                        Flag::Lowered
                    } else {
                        Flag::Raised
                    };
                }
                UnaryOp::UAdd => {}
                UnaryOp::Invert | UnaryOp::Not => return Err(FactMiss::Inapplicable),
            }
            node = AnyNodeRef::from(unary.operand.as_ref());
        } else if let AnyNodeRef::ExprNumberLiteral(lit) = node {
            return encode_numeric_order(&lit.value, neg);
        } else if let AnyNodeRef::ExprBooleanLiteral(lit) = node {
            let magnitude = u128::from(u8::from(lit.value));
            let (tag, bits) = if neg == Flag::Raised && magnitude > 0 {
                ('0', !magnitude)
            } else {
                ('1', magnitude)
            };
            return Ok(SyntaxValue::Text(format!("i{tag}{bits:032x}").into()));
        } else {
            return Err(FactMiss::Inapplicable);
        }
    }
}

/// Whether a single Python expression node itself carries side effects.
const fn is_impure_kind(kind: RuffNode) -> Flag {
    if matches!(
        kind,
        RuffNode::ExprCall
            | RuffNode::ExprAwait
            | RuffNode::ExprYield
            | RuffNode::ExprYieldFrom
            | RuffNode::ExprNamed
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether any expression in a slice carries side effects.
fn exprs_impure(exprs: &[Expr]) -> Flag {
    for expr in exprs {
        if expr_ref_is_impure(ExprRef::from(expr)) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Check whether a comprehension clause carries side effects.
fn comp_impure(clauses: &[Comprehension]) -> Flag {
    for clause in clauses {
        if expr_ref_is_impure(ExprRef::from(&clause.target)) == Flag::Raised
            || expr_ref_is_impure(ExprRef::from(&clause.iter)) == Flag::Raised
            || exprs_impure(&clause.ifs) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Check whether an interpolated string element carries side effects.
fn interpolated_elements_impure(elements: &[InterpolatedStringElement]) -> Flag {
    for element in elements {
        if let InterpolatedStringElement::Interpolation(interp) = element {
            if expr_ref_is_impure(ExprRef::from(interp.expression.as_ref())) == Flag::Raised {
                return Flag::Raised;
            }
            if let Some(spec) = &interp.format_spec
                && interpolated_elements_impure(&spec.elements) == Flag::Raised
            {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Check purity of compound collection, comprehension, and interpolated-string expressions.
fn compound_expr_impure(expr: ExprRef<'_>) -> Flag {
    if let ExprRef::Dict(node) = expr {
        for item in &node.items {
            if let Some(key) = &item.key
                && expr_ref_is_impure(ExprRef::from(key)) == Flag::Raised
            {
                return Flag::Raised;
            }
            if expr_ref_is_impure(ExprRef::from(&item.value)) == Flag::Raised {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    } else if let ExprRef::DictComp(node) = expr {
        if let Some(key) = &node.key
            && expr_ref_is_impure(ExprRef::from(key.as_ref())) == Flag::Raised
        {
            return Flag::Raised;
        }
        if expr_ref_is_impure(ExprRef::from(node.value.as_ref())) == Flag::Raised {
            Flag::Raised
        } else {
            comp_impure(&node.generators)
        }
    } else if let ExprRef::Slice(node) = expr {
        if let Some(lower) = &node.lower
            && expr_ref_is_impure(ExprRef::from(lower.as_ref())) == Flag::Raised
        {
            return Flag::Raised;
        }
        if let Some(upper) = &node.upper
            && expr_ref_is_impure(ExprRef::from(upper.as_ref())) == Flag::Raised
        {
            return Flag::Raised;
        }
        if let Some(step) = &node.step
            && expr_ref_is_impure(ExprRef::from(step.as_ref())) == Flag::Raised
        {
            return Flag::Raised;
        }
        Flag::Lowered
    } else if let ExprRef::FString(node) = expr {
        for part in &node.value {
            if let FStringPartRef::FString(fstr) = part
                && interpolated_elements_impure(&fstr.elements) == Flag::Raised
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    } else if let ExprRef::TString(node) = expr {
        for tstr in &node.value {
            if interpolated_elements_impure(&tstr.elements) == Flag::Raised {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    } else {
        Flag::Lowered
    }
}

/// Recursively determine whether evaluating `expr` can produce side effects.
///
/// Evaluating a `lambda` creates a function object without executing its body; only default
/// parameter values are evaluated at creation time.
fn expr_ref_is_impure(expr: ExprRef<'_>) -> Flag {
    match expr {
        ExprRef::Call(_)
        | ExprRef::Await(_)
        | ExprRef::Yield(_)
        | ExprRef::YieldFrom(_)
        | ExprRef::Named(_) => Flag::Raised,
        ExprRef::Lambda(lam) => {
            if let Some(params) = &lam.parameters {
                for param in params
                    .posonlyargs
                    .iter()
                    .chain(&params.args)
                    .chain(&params.kwonlyargs)
                {
                    if let Some(default) = &param.default
                        && expr_ref_is_impure(ExprRef::from(default.as_ref())) == Flag::Raised
                    {
                        return Flag::Raised;
                    }
                }
            }
            Flag::Lowered
        }
        ExprRef::BoolOp(node) => exprs_impure(&node.values),
        ExprRef::BinOp(node) => {
            if expr_ref_is_impure(ExprRef::from(node.left.as_ref())) == Flag::Raised {
                Flag::Raised
            } else {
                expr_ref_is_impure(ExprRef::from(node.right.as_ref()))
            }
        }
        ExprRef::UnaryOp(node) => expr_ref_is_impure(ExprRef::from(node.operand.as_ref())),
        ExprRef::If(node) => {
            if expr_ref_is_impure(ExprRef::from(node.test.as_ref())) == Flag::Raised
                || expr_ref_is_impure(ExprRef::from(node.body.as_ref())) == Flag::Raised
            {
                Flag::Raised
            } else {
                expr_ref_is_impure(ExprRef::from(node.orelse.as_ref()))
            }
        }
        ExprRef::Set(node) => exprs_impure(&node.elts),
        ExprRef::List(node) => exprs_impure(&node.elts),
        ExprRef::Tuple(node) => exprs_impure(&node.elts),
        ExprRef::ListComp(node) => {
            if expr_ref_is_impure(ExprRef::from(node.elt.as_ref())) == Flag::Raised {
                Flag::Raised
            } else {
                comp_impure(&node.generators)
            }
        }
        ExprRef::SetComp(node) => {
            if expr_ref_is_impure(ExprRef::from(node.elt.as_ref())) == Flag::Raised {
                Flag::Raised
            } else {
                comp_impure(&node.generators)
            }
        }
        ExprRef::Generator(node) => {
            if expr_ref_is_impure(ExprRef::from(node.elt.as_ref())) == Flag::Raised {
                Flag::Raised
            } else {
                comp_impure(&node.generators)
            }
        }
        ExprRef::Compare(node) => exprs_impure(&node.operands),
        ExprRef::Attribute(node) => expr_ref_is_impure(ExprRef::from(node.value.as_ref())),
        ExprRef::Subscript(node) => {
            if expr_ref_is_impure(ExprRef::from(node.value.as_ref())) == Flag::Raised {
                Flag::Raised
            } else {
                expr_ref_is_impure(ExprRef::from(node.slice.as_ref()))
            }
        }
        ExprRef::Starred(node) => expr_ref_is_impure(ExprRef::from(node.value.as_ref())),
        ExprRef::Dict(_)
        | ExprRef::DictComp(_)
        | ExprRef::Slice(_)
        | ExprRef::FString(_)
        | ExprRef::TString(_) => compound_expr_impure(expr),
        ExprRef::StringLiteral(_)
        | ExprRef::BytesLiteral(_)
        | ExprRef::NumberLiteral(_)
        | ExprRef::BooleanLiteral(_)
        | ExprRef::NoneLiteral(_)
        | ExprRef::EllipsisLiteral(_)
        | ExprRef::Name(_)
        | ExprRef::IpyEscapeCommand(_) => Flag::Lowered,
    }
}

/// Pure-expression predicate over Python `Expr` nodes.
fn expression_pure(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    if is_impure_kind(node.kind()) == Flag::Raised {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    let impure = expr_ref_is_impure(expr);
    Ok(SyntaxValue::Number(
        i64::from(matches!(impure, Flag::Lowered)).into(),
    ))
}
