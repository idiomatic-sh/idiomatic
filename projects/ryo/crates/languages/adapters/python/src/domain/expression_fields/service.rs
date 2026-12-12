//! The `expression_fields` service: the field each child of an expression, a string or a pattern fills, read from the typed node
//! (the fields of `Python.asdl`, by structure), in the order the children stand in the file.

use super::interface::ExpressionFields;
use super::types::ExpressionFieldWriter;
use crate::domain::labels::types::Field;
use crate::domain::node::types::ChildField;
use ruff_python_ast::{AnyNodeRef, Expr, FStringPartRef};

/// The fields of operator, conditional, and literal-collection expressions.
fn operator_and_collection_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::ExprBoolOp(expression) = node {
        ExpressionFieldsService.each(out, Field::Values, &expression.values);
    } else if let AnyNodeRef::ExprNamed(expression) = node {
        ExpressionFieldsService.put(out, Field::Target, expression.target.as_ref());
        ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
    } else if let AnyNodeRef::ExprBinOp(expression) = node {
        ExpressionFieldsService.put(out, Field::Left, expression.left.as_ref());
        ExpressionFieldsService.put(out, Field::Right, expression.right.as_ref());
    } else if let AnyNodeRef::ExprUnaryOp(expression) = node {
        ExpressionFieldsService.put(out, Field::Operand, expression.operand.as_ref());
    } else if let AnyNodeRef::ExprIf(expression) = node {
        ExpressionFieldsService.put(out, Field::Body, expression.body.as_ref());
        ExpressionFieldsService.put(out, Field::Test, expression.test.as_ref());
        ExpressionFieldsService.put(out, Field::Orelse, expression.orelse.as_ref());
    } else if let AnyNodeRef::ExprDict(expression) = node {
        for item in &expression.items {
            ExpressionFieldsService.maybe(out, Field::Keys, item.key.as_ref());
            ExpressionFieldsService.put(out, Field::Values, &item.value);
        }
    } else if let AnyNodeRef::ExprSet(expression) = node {
        ExpressionFieldsService.each(out, Field::Elts, &expression.elts);
    } else if let AnyNodeRef::ExprList(expression) = node {
        ExpressionFieldsService.each(out, Field::Elts, &expression.elts);
    } else if let AnyNodeRef::ExprTuple(expression) = node {
        ExpressionFieldsService.each(out, Field::Elts, &expression.elts);
    } else {
        // Other expression kinds are handled by sibling helpers.
    }
}

/// The fields of comprehensions, coroutines, calls, attributes, subscripts, slices, and keywords.
fn comprehension_and_access_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::ExprListComp(expression) = node {
        ExpressionFieldsService.put(out, Field::Elt, expression.elt.as_ref());
        for generator in &expression.generators {
            ExpressionFieldsService.put(out, Field::Generators, generator);
        }
    } else if let AnyNodeRef::ExprSetComp(expression) = node {
        ExpressionFieldsService.put(out, Field::Elt, expression.elt.as_ref());
        for generator in &expression.generators {
            ExpressionFieldsService.put(out, Field::Generators, generator);
        }
    } else if let AnyNodeRef::ExprGenerator(expression) = node {
        ExpressionFieldsService.put(out, Field::Elt, expression.elt.as_ref());
        for generator in &expression.generators {
            ExpressionFieldsService.put(out, Field::Generators, generator);
        }
    } else if let AnyNodeRef::ExprDictComp(expression) = node {
        // An unpacking comprehension, `{**each for each in all}`, has one expression: the standard holds it as the key.
        match expression.key.as_deref() {
            Some(key) => {
                ExpressionFieldsService.put(out, Field::Key, key);
                ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
            }
            None => ExpressionFieldsService.put(out, Field::Key, expression.value.as_ref()),
        }
        for generator in &expression.generators {
            ExpressionFieldsService.put(out, Field::Generators, generator);
        }
    } else if let AnyNodeRef::Comprehension(clause) = node {
        ExpressionFieldsService.put(out, Field::Target, &clause.target);
        ExpressionFieldsService.put(out, Field::Iter, &clause.iter);
        ExpressionFieldsService.each(out, Field::Ifs, &clause.ifs);
    } else if let AnyNodeRef::ExprAwait(expression) = node {
        ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
    } else if let AnyNodeRef::ExprYield(expression) = node {
        ExpressionFieldsService.maybe(out, Field::Value, expression.value.as_deref());
    } else if let AnyNodeRef::ExprYieldFrom(expression) = node {
        ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
    } else if let AnyNodeRef::ExprCompare(expression) = node {
        if let Some((first, rest)) = expression.operands.split_first() {
            ExpressionFieldsService.put(out, Field::Left, first);
            ExpressionFieldsService.each(out, Field::Comparators, rest);
        }
    } else if let AnyNodeRef::ExprCall(expression) = node {
        ExpressionFieldsService.put(out, Field::Func, expression.func.as_ref());
    } else if let AnyNodeRef::ExprSubscript(expression) = node {
        ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
        ExpressionFieldsService.put(out, Field::Slice, expression.slice.as_ref());
    } else if let AnyNodeRef::ExprStarred(expression) = node {
        ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
    } else if let AnyNodeRef::ExprSlice(expression) = node {
        ExpressionFieldsService.maybe(out, Field::Lower, expression.lower.as_deref());
        ExpressionFieldsService.maybe(out, Field::Upper, expression.upper.as_deref());
        ExpressionFieldsService.maybe(out, Field::Step, expression.step.as_deref());
    } else if let AnyNodeRef::Keyword(keyword) = node {
        if let Some(name) = &keyword.arg {
            ExpressionFieldsService.put(out, Field::Arg, name);
        }
        ExpressionFieldsService.put(out, Field::Value, &keyword.value);
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The fields of a string, an f-string, a t-string and their parts.
fn string_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::ExprStringLiteral(literal) = node {
        for part in &literal.value {
            ExpressionFieldsService.put(out, Field::Value, part);
        }
    } else if let AnyNodeRef::ExprBytesLiteral(literal) = node {
        for part in &literal.value {
            ExpressionFieldsService.put(out, Field::Value, part);
        }
    } else if let AnyNodeRef::ExprFString(string) = node {
        for part in &string.value {
            match part {
                FStringPartRef::Literal(literal) => {
                    ExpressionFieldsService.put(out, Field::Values, literal);
                }
                FStringPartRef::FString(formatted) => {
                    ExpressionFieldsService.put(out, Field::None, formatted);
                }
            }
        }
    } else if let AnyNodeRef::FString(string) = node {
        for element in &string.elements {
            ExpressionFieldsService.put(out, Field::Values, element);
        }
    } else if let AnyNodeRef::TString(string) = node {
        for element in &string.elements {
            ExpressionFieldsService.put(out, Field::Values, element);
        }
    } else if let AnyNodeRef::InterpolatedStringFormatSpec(spec) = node {
        for element in &spec.elements {
            ExpressionFieldsService.put(out, Field::Values, element);
        }
    } else if let AnyNodeRef::InterpolatedElement(element) = node {
        ExpressionFieldsService.put(out, Field::Value, element.expression.as_ref());
        if let Some(spec) = &element.format_spec {
            ExpressionFieldsService.put(out, Field::FormatSpec, spec.as_ref());
        }
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The fields of a pattern of a `match` and its parts.
fn pattern_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::PatternMatchValue(pattern) = node {
        ExpressionFieldsService.put(out, Field::Value, pattern.value.as_ref());
    } else if let AnyNodeRef::PatternMatchClass(pattern) = node {
        ExpressionFieldsService.put(out, Field::Cls, pattern.cls.as_ref());
        ExpressionFieldsService.put(out, Field::None, &pattern.arguments);
    } else if let AnyNodeRef::PatternArguments(arguments) = node {
        for pattern in &arguments.patterns {
            ExpressionFieldsService.put(out, Field::Patterns, pattern);
        }
    } else if let AnyNodeRef::PatternKeyword(keyword) = node {
        ExpressionFieldsService.put(out, Field::KwdAttrs, &keyword.attr);
        ExpressionFieldsService.put(out, Field::KwdPatterns, &keyword.pattern);
    } else if let AnyNodeRef::PatternMatchOr(pattern) = node {
        for alternative in &pattern.patterns {
            ExpressionFieldsService.put(out, Field::Patterns, alternative);
        }
    } else if let AnyNodeRef::PatternMatchSequence(pattern) = node {
        for element in &pattern.patterns {
            ExpressionFieldsService.put(out, Field::Patterns, element);
        }
    } else if let AnyNodeRef::PatternMatchMapping(pattern) = node {
        ExpressionFieldsService.each(out, Field::Keys, &pattern.keys);
        for value in &pattern.patterns {
            ExpressionFieldsService.put(out, Field::Patterns, value);
        }
        if let Some(rest) = &pattern.rest {
            ExpressionFieldsService.put(out, Field::Rest, rest);
        }
    } else if let AnyNodeRef::PatternMatchAs(pattern) = node {
        if let Some(inner) = &pattern.pattern {
            ExpressionFieldsService.put(out, Field::Pattern, inner.as_ref());
        }
        if let Some(name) = &pattern.name {
            ExpressionFieldsService.put(out, Field::Name, name);
        }
    } else if let AnyNodeRef::PatternMatchStar(pattern) = node {
        if let Some(name) = &pattern.name {
            ExpressionFieldsService.put(out, Field::Name, name);
        }
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The `expression_fields` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ExpressionFieldsService;

impl ExpressionFields for ExpressionFieldsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = ExpressionFieldWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        ExpressionFieldWriter { instruments }
    }

    fn put<'t>(
        &self,
        out: &mut Vec<ChildField<'t>>,
        field: Field,
        child: impl Into<AnyNodeRef<'t>>,
    ) {
        out.push(ChildField {
            child: child.into(),
            field,
        });
    }

    fn each<'t>(&self, out: &mut Vec<ChildField<'t>>, field: Field, expressions: &'t [Expr]) {
        for expression in expressions {
            ExpressionFieldsService.put(out, field, expression);
        }
    }

    fn maybe<'t>(&self, out: &mut Vec<ChildField<'t>>, field: Field, expression: Option<&'t Expr>) {
        if let Some(present) = expression {
            ExpressionFieldsService.put(out, field, present);
        }
    }
}

impl<I: ryo_language::Instruments> super::interface::ProjectExpressions
    for ExpressionFieldWriter<'_, I>
{
    fn attribute_fields<'t>(
        &self,
        expression: &'t ruff_python_ast::ExprAttribute,
        out: &mut Vec<ChildField<'t>>,
    ) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionFieldWriter.attribute_fields)
            )
            .into(),
            || {
                ExpressionFieldsService.put(out, Field::Value, expression.value.as_ref());
                ExpressionFieldsService.put(out, Field::Attr, &expression.attr);
            },
        );
    }
    fn expression_child_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
        if let AnyNodeRef::ExprAttribute(expression) = node {
            self.attribute_fields(expression, out);
            return;
        }
        operator_and_collection_fields(node, out);
        comprehension_and_access_fields(node, out);
        string_fields(node, out);
        pattern_fields(node, out);
    }
}
