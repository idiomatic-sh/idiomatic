//! The `expression_fields` service: the field each child of an expression, a string or a pattern fills, read from the typed node
//! (the fields of `Python.asdl`, by structure), in the order the children stand in the file.
use super::interface::ExpressionFieldsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::node::types::{ChildField, ChildFields, OptionalExpr};
use ruff_python_ast::{AnyNodeRef, Expr, ExprAttribute, FStringPartRef};
use ryo_language::Instruments;

/// Places expression children in source order using the parser worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct ExpressionFieldsService<I> {
    /// Shared by ordinary expressions and embedded annotations.
    instruments: I,
}

impl<I: Instruments> ExpressionFieldsService<I> {
    /// Bind the writer when linking the Python syntax adapter.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// The fields of operator, conditional, and literal-collection expressions.
    fn operator_and_collection_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ExprBoolOp(expression) = node {
            self.each(out, Field::Values, &expression.values);
        } else if let AnyNodeRef::ExprNamed(expression) = node {
            self.put(out, Field::Target, expression.target.as_ref());
            self.put(out, Field::Value, expression.value.as_ref());
        } else if let AnyNodeRef::ExprBinOp(expression) = node {
            self.put(out, Field::Left, expression.left.as_ref());
            self.put(out, Field::Right, expression.right.as_ref());
        } else if let AnyNodeRef::ExprUnaryOp(expression) = node {
            self.put(out, Field::Operand, expression.operand.as_ref());
        } else if let AnyNodeRef::ExprIf(expression) = node {
            self.put(out, Field::Body, expression.body.as_ref());
            self.put(out, Field::Test, expression.test.as_ref());
            self.put(out, Field::Orelse, expression.orelse.as_ref());
        } else if let AnyNodeRef::ExprDict(expression) = node {
            for item in &expression.items {
                self.maybe(out, Field::Keys, OptionalExpr::from(item.key.as_ref()));
                self.put(out, Field::Values, &item.value);
            }
        } else if let AnyNodeRef::ExprSet(expression) = node {
            self.each(out, Field::Elts, &expression.elts);
        } else if let AnyNodeRef::ExprList(expression) = node {
            self.each(out, Field::Elts, &expression.elts);
        } else if let AnyNodeRef::ExprTuple(expression) = node {
            self.each(out, Field::Elts, &expression.elts);
        } else {
            // Other expression kinds are handled by sibling helpers.
        }
    }

    /// The fields of comprehensions, coroutines, calls, attributes, subscripts, slices, and keywords.
    fn comprehension_and_access_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ExprListComp(expression) = node {
            self.put(out, Field::Elt, expression.elt.as_ref());
            for generator in &expression.generators {
                self.put(out, Field::Generators, generator);
            }
        } else if let AnyNodeRef::ExprSetComp(expression) = node {
            self.put(out, Field::Elt, expression.elt.as_ref());
            for generator in &expression.generators {
                self.put(out, Field::Generators, generator);
            }
        } else if let AnyNodeRef::ExprGenerator(expression) = node {
            self.put(out, Field::Elt, expression.elt.as_ref());
            for generator in &expression.generators {
                self.put(out, Field::Generators, generator);
            }
        } else if let AnyNodeRef::ExprDictComp(expression) = node {
            // An unpacking comprehension, `{**each for each in all}`, has one expression: the standard holds it as the key.
            match expression.key.as_deref() {
                Some(key) => {
                    self.put(out, Field::Key, key);
                    self.put(out, Field::Value, expression.value.as_ref());
                }
                None => self.put(out, Field::Key, expression.value.as_ref()),
            }
            for generator in &expression.generators {
                self.put(out, Field::Generators, generator);
            }
        } else if let AnyNodeRef::Comprehension(clause) = node {
            self.put(out, Field::Target, &clause.target);
            self.put(out, Field::Iter, &clause.iter);
            self.each(out, Field::Ifs, &clause.ifs);
        } else if let AnyNodeRef::ExprAwait(expression) = node {
            self.put(out, Field::Value, expression.value.as_ref());
        } else if let AnyNodeRef::ExprYield(expression) = node {
            self.maybe(
                out,
                Field::Value,
                OptionalExpr::from(expression.value.as_deref()),
            );
        } else if let AnyNodeRef::ExprYieldFrom(expression) = node {
            self.put(out, Field::Value, expression.value.as_ref());
        } else if let AnyNodeRef::ExprCompare(expression) = node {
            if let Some((first, rest)) = expression.operands.split_first() {
                self.put(out, Field::Left, first);
                self.each(out, Field::Comparators, rest);
            }
        } else if let AnyNodeRef::ExprCall(expression) = node {
            self.put(out, Field::Func, expression.func.as_ref());
        } else if let AnyNodeRef::ExprSubscript(expression) = node {
            self.put(out, Field::Value, expression.value.as_ref());
            self.put(out, Field::Slice, expression.slice.as_ref());
        } else if let AnyNodeRef::ExprStarred(expression) = node {
            self.put(out, Field::Value, expression.value.as_ref());
        } else if let AnyNodeRef::ExprSlice(expression) = node {
            self.maybe(
                out,
                Field::Lower,
                OptionalExpr::from(expression.lower.as_deref()),
            );
            self.maybe(
                out,
                Field::Upper,
                OptionalExpr::from(expression.upper.as_deref()),
            );
            self.maybe(
                out,
                Field::Step,
                OptionalExpr::from(expression.step.as_deref()),
            );
        } else if let AnyNodeRef::Keyword(keyword) = node {
            if let Some(name) = &keyword.arg {
                self.put(out, Field::Arg, name);
            }
            self.put(out, Field::Value, &keyword.value);
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }

    /// The fields of a string, an f-string, a t-string and their parts.
    fn string_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ExprStringLiteral(literal) = node {
            for part in &literal.value {
                self.put(out, Field::Value, part);
            }
        } else if let AnyNodeRef::ExprBytesLiteral(literal) = node {
            for part in &literal.value {
                self.put(out, Field::Value, part);
            }
        } else if let AnyNodeRef::ExprFString(string) = node {
            for part in &string.value {
                match part {
                    FStringPartRef::Literal(literal) => {
                        self.put(out, Field::Values, literal);
                    }
                    FStringPartRef::FString(formatted) => {
                        self.put(out, Field::None, formatted);
                    }
                }
            }
        } else if let AnyNodeRef::FString(string) = node {
            for element in &string.elements {
                self.put(out, Field::Values, element);
            }
        } else if let AnyNodeRef::TString(string) = node {
            for element in &string.elements {
                self.put(out, Field::Values, element);
            }
        } else if let AnyNodeRef::InterpolatedStringFormatSpec(spec) = node {
            for element in &spec.elements {
                self.put(out, Field::Values, element);
            }
        } else if let AnyNodeRef::InterpolatedElement(element) = node {
            self.put(out, Field::Value, element.expression.as_ref());
            if let Some(spec) = &element.format_spec {
                self.put(out, Field::FormatSpec, spec.as_ref());
            }
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }

    /// The fields of a pattern of a `match` and its parts.
    fn pattern_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::PatternMatchValue(pattern) = node {
            self.put(out, Field::Value, pattern.value.as_ref());
        } else if let AnyNodeRef::PatternMatchClass(pattern) = node {
            self.put(out, Field::Cls, pattern.cls.as_ref());
            self.put(out, Field::None, &pattern.arguments);
        } else if let AnyNodeRef::PatternArguments(arguments) = node {
            for pattern in &arguments.patterns {
                self.put(out, Field::Patterns, pattern);
            }
        } else if let AnyNodeRef::PatternKeyword(keyword) = node {
            self.put(out, Field::KwdAttrs, &keyword.attr);
            self.put(out, Field::KwdPatterns, &keyword.pattern);
        } else if let AnyNodeRef::PatternMatchOr(pattern) = node {
            for alternative in &pattern.patterns {
                self.put(out, Field::Patterns, alternative);
            }
        } else if let AnyNodeRef::PatternMatchSequence(pattern) = node {
            for element in &pattern.patterns {
                self.put(out, Field::Patterns, element);
            }
        } else if let AnyNodeRef::PatternMatchMapping(pattern) = node {
            self.each(out, Field::Keys, &pattern.keys);
            for value in &pattern.patterns {
                self.put(out, Field::Patterns, value);
            }
            if let Some(rest) = &pattern.rest {
                self.put(out, Field::Rest, rest);
            }
        } else if let AnyNodeRef::PatternMatchAs(pattern) = node {
            if let Some(inner) = &pattern.pattern {
                self.put(out, Field::Pattern, inner.as_ref());
            }
            if let Some(name) = &pattern.name {
                self.put(out, Field::Name, name);
            }
        } else if let AnyNodeRef::PatternMatchStar(pattern) = node {
            if let Some(name) = &pattern.name {
                self.put(out, Field::Name, name);
            }
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }
}

impl<I: Instruments> ExpressionFieldsServicePort for ExpressionFieldsService<I> {
    fn put<'t>(&self, out: &mut ChildFields<'t>, field: Field, child: impl Into<AnyNodeRef<'t>>) {
        out.push(ChildField {
            child: child.into(),
            field,
        });
    }

    fn each<'t>(&self, out: &mut ChildFields<'t>, field: Field, expressions: &'t [Expr]) {
        for expression in expressions {
            self.put(out, field, expression);
        }
    }

    fn maybe<'t>(&self, out: &mut ChildFields<'t>, field: Field, expression: OptionalExpr<'t>) {
        if let OptionalExpr::Present(present) = expression {
            self.put(out, field, present);
        }
    }

    fn attribute_fields<'t>(&self, expression: &'t ExprAttribute, out: &mut ChildFields<'t>) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                // Keep the existing replay point across the writer migration.
                stringify!(ExpressionFieldWriter.attribute_fields)
            )
            .into(),
            || {
                self.put(out, Field::Value, expression.value.as_ref());
                self.put(out, Field::Attr, &expression.attr);
            },
        );
    }
    fn expression_child_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ExprAttribute(expression) = node {
            self.attribute_fields(expression, out);
            return;
        }
        self.operator_and_collection_fields(node, out);
        self.comprehension_and_access_fields(node, out);
        self.string_fields(node, out);
        self.pattern_fields(node, out);
    }
}
