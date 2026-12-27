//! Node-local Python language facts (names, strings, numbers, and purity).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, NEG_BIGINT_PREFIX, OCT_LOWER, OCT_UPPER,
};
use super::super::schemas;
use super::super::types::{FactBytesLookup, FactMiss, SourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use core::fmt::Write as _;
use ruff_python_ast::{
    AnyNodeRef, Comprehension, Expr, ExprRef, FStringPartRef, InterpolatedStringElement,
    NodeKind as RuffNode, Number, UnaryOp,
};
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

/// Immutable capability contract for the Python `ruff_python_parser` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::FlowReachable)
        .without(SyntaxProperty::FlowImplicitReturn)
        .without(SyntaxProperty::FlowPath)
        .without(SyntaxProperty::PatternStatus)
        .without(SyntaxProperty::PatternFlags)
        .without(SyntaxProperty::PatternCharacter)
        .without(SyntaxProperty::PatternClass)
        .without(SyntaxProperty::PatternReference)
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue);
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    for field in [
        Field::Args,
        Field::Bases,
        Field::Body,
        Field::Cases,
        Field::Comparators,
        Field::DecoratorList,
        Field::Elts,
        Field::Finalbody,
        Field::Generators,
        Field::Handlers,
        Field::Ifs,
        Field::Items,
        Field::Keys,
        Field::Keywords,
        Field::Kwonlyargs,
        Field::Names,
        Field::Orelse,
        Field::Patterns,
        Field::Posonlyargs,
        Field::Targets,
        Field::Value,
        Field::Values,
    ] {
        multi_valued_fields.insert(FieldCode::from(field));
    }
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        multi_valued_fields,
    }
}

/// Report whether `property` is supported by the Python `ruff_python_parser` adapter.
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
    ) {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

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

/// Inspect `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without heap allocation on ASCII identifiers.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    node: AnyNodeRef<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesLookup<R> {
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
        let Some(arg) = kw.arg.as_ref() else {
            return FactBytesLookup::Absent;
        };
        arg.as_str()
    } else {
        return FactBytesLookup::Absent;
    };
    if text.is_ascii() {
        FactBytesLookup::Found(inspect(text.as_bytes()))
    } else {
        let norm = schemas::nfkc_ident(text);
        FactBytesLookup::Found(inspect(norm.as_bytes()))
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

/// Effective arithmetic sign accumulated from leading unary `+`/`-` operators.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumericSign {
    /// Positive (zero or an even number of leading unary `-` operators).
    Positive,
    /// Negative (an odd number of leading unary `-` operators).
    Negative,
}

impl NumericSign {
    /// Flip the sign for one unary negation (`-`).
    const fn negate(self) -> Self {
        match self {
            Self::Positive => Self::Negative,
            Self::Negative => Self::Positive,
        }
    }
}

/// Convert one 4-bit nibble (`0..=15`) into its lowercase ASCII hexadecimal character.
fn hex_nibble(nibble: u8) -> char {
    let digit = nibble & 0x0f;
    if digit < 10 {
        char::from(b'0' + digit)
    } else {
        char::from(b'a' + (digit - 10))
    }
}

/// Append big-endian lowercase hexadecimal digits of `bytes` into `out`.
fn push_hex_bytes<const N: usize>(out: &mut String, bytes: [u8; N]) {
    for byte in bytes {
        out.push(hex_nibble(byte >> 4));
        out.push(hex_nibble(byte & 0x0f));
    }
}

/// Encode a `u128` magnitude and sign into a lexicographically sortable integer order key.
fn encode_u128_order(magnitude: u128, sign: NumericSign) -> SyntaxValue {
    let (tag, bits) = if sign == NumericSign::Negative && magnitude > 0 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut out = String::with_capacity(34_usize);
    out.push('i');
    out.push(tag);
    push_hex_bytes(&mut out, bits.to_be_bytes());
    SyntaxValue::Text(out.into())
}

/// Encode a parsed Ruff `Number` with `sign` into a lexicographically sortable order key.
fn encode_numeric_order(number: &Number, sign: NumericSign) -> Result<SyntaxValue, FactMiss> {
    let is_neg = sign == NumericSign::Negative;
    match number {
        Number::Int(int) => {
            if let Some(value) = int.as_u64() {
                return Ok(encode_u128_order(u128::from(value), sign));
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
                let mut pos = String::with_capacity(digits.len() + 10);
                pos.push_str("i2");
                if write!(pos, "{len:08x}").is_err() {
                    return Err(FactMiss::Overflow);
                }
                pos.push_str(&digits);
                pos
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
            let mut out = String::with_capacity(17_usize);
            out.push('f');
            push_hex_bytes(&mut out, ordered.to_be_bytes());
            Ok(SyntaxValue::Text(out.into()))
        }
        Number::Complex { .. } => Err(FactMiss::Inapplicable),
    }
}

/// Encode a Python boolean literal with `sign` into the same sortable integer order domain.
fn encode_boolean_order(value: u8, sign: NumericSign) -> SyntaxValue {
    encode_u128_order(u128::from(value), sign)
}

/// Lexicographically sortable numeric order key for Python integer/float literals (with optional unary signs).
fn numeric_order_fact(mut node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut sign = NumericSign::Positive;
    loop {
        if let AnyNodeRef::ExprUnaryOp(unary) = node {
            match unary.op {
                UnaryOp::USub => sign = sign.negate(),
                UnaryOp::UAdd => {}
                UnaryOp::Invert | UnaryOp::Not => return Err(FactMiss::Inapplicable),
            }
            node = AnyNodeRef::from(unary.operand.as_ref());
        } else if let AnyNodeRef::ExprNumberLiteral(lit) = node {
            return encode_numeric_order(&lit.value, sign);
        } else if let AnyNodeRef::ExprBooleanLiteral(lit) = node {
            return Ok(encode_boolean_order(u8::from(lit.value), sign));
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

/// Worklist item for iterative expression-purity traversal.
enum PurityWork<'a> {
    /// Inspect one expression subtree.
    Expr(ExprRef<'a>),
    /// Inspect interpolated string elements and nested format specs.
    Interp(&'a [InterpolatedStringElement]),
}

/// Queue every expression in `exprs` onto `stack`.
fn push_purity_exprs<'a>(exprs: &'a [Expr], stack: &mut Vec<PurityWork<'a>>) {
    stack.extend(
        exprs
            .iter()
            .map(|expr| PurityWork::Expr(ExprRef::from(expr))),
    );
}

/// Queue comprehension clause sub-expressions onto `stack`.
fn push_comp_work<'a>(clauses: &'a [Comprehension], stack: &mut Vec<PurityWork<'a>>) {
    for clause in clauses {
        stack.push(PurityWork::Expr(ExprRef::from(&clause.target)));
        stack.push(PurityWork::Expr(ExprRef::from(&clause.iter)));
        push_purity_exprs(&clause.ifs, stack);
    }
}

/// Queue compound collection, comprehension, slice, and interpolated-string sub-expressions onto `stack`.
fn push_compound_purity_work<'a>(expr: ExprRef<'a>, stack: &mut Vec<PurityWork<'a>>) {
    if let ExprRef::Dict(node) = expr {
        for item in &node.items {
            if let Some(key) = &item.key {
                stack.push(PurityWork::Expr(ExprRef::from(key)));
            }
            stack.push(PurityWork::Expr(ExprRef::from(&item.value)));
        }
    } else if let ExprRef::DictComp(node) = expr {
        if let Some(key) = &node.key {
            stack.push(PurityWork::Expr(ExprRef::from(key.as_ref())));
        }
        stack.push(PurityWork::Expr(ExprRef::from(node.value.as_ref())));
        push_comp_work(&node.generators, stack);
    } else if let ExprRef::Slice(node) = expr {
        if let Some(lower) = &node.lower {
            stack.push(PurityWork::Expr(ExprRef::from(lower.as_ref())));
        }
        if let Some(upper) = &node.upper {
            stack.push(PurityWork::Expr(ExprRef::from(upper.as_ref())));
        }
        if let Some(step) = &node.step {
            stack.push(PurityWork::Expr(ExprRef::from(step.as_ref())));
        }
    } else if let ExprRef::FString(node) = expr {
        for part in &node.value {
            if let FStringPartRef::FString(fstr) = part {
                stack.push(PurityWork::Interp(&fstr.elements));
            }
        }
    } else if let ExprRef::TString(node) = expr {
        for tstr in &node.value {
            stack.push(PurityWork::Interp(&tstr.elements));
        }
    } else {
        // Other expression variants are handled directly in `expr_ref_is_impure`.
    }
}

/// Queue interpolated string elements onto `stack`.
fn push_interp_work<'a>(
    elements: &'a [InterpolatedStringElement],
    stack: &mut Vec<PurityWork<'a>>,
) {
    for element in elements {
        if let InterpolatedStringElement::Interpolation(interp) = element {
            stack.push(PurityWork::Expr(ExprRef::from(interp.expression.as_ref())));
            if let Some(spec) = &interp.format_spec {
                stack.push(PurityWork::Interp(&spec.elements));
            }
        }
    }
}

/// Iteratively determine whether evaluating `root` can produce side effects.
///
/// Evaluating a `lambda` creates a function object without executing its body; only default
/// parameter values are evaluated at creation time.
fn expr_ref_is_impure(root: ExprRef<'_>) -> Flag {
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
        return Flag::Lowered;
    }
    let mut stack = vec![PurityWork::Expr(root)];
    while let Some(work) = stack.pop() {
        let expr = match work {
            PurityWork::Expr(expr) => expr,
            PurityWork::Interp(elements) => {
                push_interp_work(elements, &mut stack);
                continue;
            }
        };
        match expr {
            ExprRef::Call(_)
            | ExprRef::Await(_)
            | ExprRef::Yield(_)
            | ExprRef::YieldFrom(_)
            | ExprRef::Named(_) => return Flag::Raised,
            ExprRef::Lambda(lam) => {
                if let Some(params) = &lam.parameters {
                    stack.extend(
                        params
                            .posonlyargs
                            .iter()
                            .chain(&params.args)
                            .chain(&params.kwonlyargs)
                            .filter_map(|param| param.default.as_deref())
                            .map(|default| PurityWork::Expr(ExprRef::from(default))),
                    );
                }
            }
            ExprRef::BoolOp(node) => push_purity_exprs(&node.values, &mut stack),
            ExprRef::BinOp(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.left.as_ref())));
                stack.push(PurityWork::Expr(ExprRef::from(node.right.as_ref())));
            }
            ExprRef::UnaryOp(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.operand.as_ref())));
            }
            ExprRef::If(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.test.as_ref())));
                stack.push(PurityWork::Expr(ExprRef::from(node.body.as_ref())));
                stack.push(PurityWork::Expr(ExprRef::from(node.orelse.as_ref())));
            }
            ExprRef::Set(node) => push_purity_exprs(&node.elts, &mut stack),
            ExprRef::List(node) => push_purity_exprs(&node.elts, &mut stack),
            ExprRef::Tuple(node) => push_purity_exprs(&node.elts, &mut stack),
            ExprRef::ListComp(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.elt.as_ref())));
                push_comp_work(&node.generators, &mut stack);
            }
            ExprRef::SetComp(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.elt.as_ref())));
                push_comp_work(&node.generators, &mut stack);
            }
            ExprRef::Generator(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.elt.as_ref())));
                push_comp_work(&node.generators, &mut stack);
            }
            ExprRef::Compare(node) => push_purity_exprs(&node.operands, &mut stack),
            ExprRef::Attribute(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::Subscript(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.value.as_ref())));
                stack.push(PurityWork::Expr(ExprRef::from(node.slice.as_ref())));
            }
            ExprRef::Starred(node) => {
                stack.push(PurityWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::Dict(_)
            | ExprRef::DictComp(_)
            | ExprRef::Slice(_)
            | ExprRef::FString(_)
            | ExprRef::TString(_) => push_compound_purity_work(expr, &mut stack),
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
    Flag::Lowered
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
