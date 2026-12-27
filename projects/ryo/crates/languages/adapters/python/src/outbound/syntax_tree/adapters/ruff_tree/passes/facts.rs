//! Node-local Python language facts (names, strings, numbers, and purity).

mod bigint;
mod constant;
mod numeric;

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{FactBytesLookup, FactMiss, SourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use ruff_python_ast::{
    AnyNodeRef, Comprehension, ExprRef, FStringPartRef, InterpolatedStringElement,
    NodeKind as RuffNode, Number,
};
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

/// Immutable capability contract for the Python `ruff_python_parser` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .with(SyntaxProperty::ConstantKey)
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
        string_decoded_source: StringDecodedSource::LocalSpan,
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
        SyntaxProperty::ExpressionPure => {
            Ok(PurityWalker::expression_pure(node).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ConstantKey => {
            Ok(constant::constant_key(node).unwrap_or(SyntaxValue::Absent))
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

/// Borrow `source[start..end]`, returning `""` if the span is out of bounds.
#[inline]
fn slice_source(source: SourceText<'_>, start: usize, end: usize) -> &str {
    let Some(slice) = source.0.get(start..end) else {
        return "";
    };
    slice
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
            slice_source(source, start, end),
        )
    } else if let AnyNodeRef::StringLiteral(part) = node {
        let start = usize::from(part.range().start());
        let end = usize::from(part.range().end());
        (
            part.value.to_string(),
            part.flags.prefix().is_raw(),
            slice_source(source, start, end),
        )
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = node {
        let start = usize::from(expr.range().start());
        let end = usize::from(expr.range().end());
        let is_raw = expr.value.iter().all(|part| part.flags.prefix().is_raw());
        let decoded: String = expr.value.bytes().map(char::from).collect();
        (decoded, is_raw, slice_source(source, start, end))
    } else if let AnyNodeRef::BytesLiteral(part) = node {
        let start = usize::from(part.range().start());
        let end = usize::from(part.range().end());
        let decoded: String = part.value.iter().copied().map(char::from).collect();
        (
            decoded,
            part.flags.prefix().is_raw(),
            slice_source(source, start, end),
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
        return numeric::numeric_order_fact(node);
    }
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let start = usize::from(lit.range().start());
    let end = usize::from(lit.range().end());
    let raw = slice_source(source, start, end);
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

/// Worklist item for iterative expression-purity traversal.
enum PurityWork<'a> {
    /// Inspect one expression subtree.
    Expr(ExprRef<'a>),
    /// Inspect interpolated string elements and nested format specs.
    Interp(&'a [InterpolatedStringElement]),
}

/// Iterative expression-purity checker owning its explicit traversal worklist.
struct PurityWalker<'a> {
    /// Pending sub-expressions and interpolated string element slices.
    stack: Vec<PurityWork<'a>>,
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
            self.stack.extend(
                clause
                    .ifs
                    .iter()
                    .map(|cond| PurityWork::Expr(ExprRef::from(cond))),
            );
        }
    }

    /// Queue child expressions for scalar-nesting, sequence, operator, and lambda nodes.
    fn push_simple(&mut self, expr: ExprRef<'a>) {
        match expr {
            ExprRef::Lambda(lam) => {
                if let Some(params) = &lam.parameters {
                    self.stack.extend(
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
            ExprRef::BoolOp(item) => self.stack.extend(
                item.values
                    .iter()
                    .map(|val| PurityWork::Expr(ExprRef::from(val))),
            ),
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
            ExprRef::Set(item) => self.stack.extend(
                item.elts
                    .iter()
                    .map(|elt| PurityWork::Expr(ExprRef::from(elt))),
            ),
            ExprRef::List(item) => self.stack.extend(
                item.elts
                    .iter()
                    .map(|elt| PurityWork::Expr(ExprRef::from(elt))),
            ),
            ExprRef::Tuple(item) => self.stack.extend(
                item.elts
                    .iter()
                    .map(|elt| PurityWork::Expr(ExprRef::from(elt))),
            ),
            ExprRef::Compare(item) => self.stack.extend(
                item.operands
                    .iter()
                    .map(|op| PurityWork::Expr(ExprRef::from(op))),
            ),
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

    /// Pure-expression predicate over Python `Expr` nodes.
    ///
    /// Evaluating a `lambda` creates a function object without executing its body; only default
    /// parameter values are evaluated at creation time.
    fn expression_pure(node: AnyNodeRef<'a>) -> Result<SyntaxValue, FactMiss> {
        let root = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
        if matches!(
            node.kind(),
            RuffNode::ExprCall
                | RuffNode::ExprAwait
                | RuffNode::ExprYield
                | RuffNode::ExprYieldFrom
                | RuffNode::ExprNamed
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
        let mut walker = Self {
            stack: Vec::with_capacity(8_usize),
        };
        walker.stack.push(PurityWork::Expr(root));
        while let Some(work) = walker.stack.pop() {
            let expr = match work {
                PurityWork::Expr(expr) => expr,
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
                ExprRef::Dict(_)
                | ExprRef::Slice(_)
                | ExprRef::FString(_)
                | ExprRef::TString(_) => walker.push_compound(expr),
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
}
