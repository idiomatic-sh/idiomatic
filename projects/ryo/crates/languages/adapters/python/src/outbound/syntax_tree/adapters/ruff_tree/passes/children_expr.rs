//! Zero-alloc direct child enumeration for Python expressions, strings, and patterns.

use super::super::types::{AnnotationOrigin, ParentNode, PyNode, StringContext};
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, Expr, FStringPartRef, Identifier, PatternOrKeyword};
use ruff_text_size::Ranged as _;
use ryo_language::{FieldCode, Flag};

/// Monomorphized zero-alloc child sink (collection or direct recursive preorder walk).
pub(super) trait ChildEmit<'ast> {
    /// Emit one general direct child production.
    fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    );

    /// Emit one `Identifier` child with compile-time known leaf/kind/tag metadata.
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    );

    /// Emit one `Expr` child with fast specialization for high-frequency expression variants.
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    );
}

/// Unfiltered child sink collecting every direct child into a `Vec<PyNode>`.
pub(super) struct AllSink<'a, 'ast>(pub(super) &'a mut Vec<PyNode<'ast>>);

impl<'ast> ChildEmit<'ast> for AllSink<'_, 'ast> {
    #[inline]
    fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    ) {
        self.0.push(PyNode {
            ast,
            parent: ParentNode::Node(parent_ast),
            field,
            field_code: FieldCode::from(field),
            strings: child_strings,
            origin,
        });
    }

    #[inline]
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::Identifier(ident),
            field,
        );
    }

    #[inline]
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::from(expr),
            field,
        );
    }
}

/// Field-filtered child sink collecting only direct children matching `wanted`.
pub(super) struct FilteredSink<'a, 'ast> {
    /// Target vocabulary field code to keep.
    pub(super) wanted: FieldCode,
    /// Destination child vector.
    pub(super) out: &'a mut Vec<PyNode<'ast>>,
}

impl<'ast> ChildEmit<'ast> for FilteredSink<'_, 'ast> {
    #[inline]
    fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    ) {
        let field_code = FieldCode::from(field);
        if field_code == self.wanted {
            self.out.push(PyNode {
                ast,
                parent: ParentNode::Node(parent_ast),
                field,
                field_code,
                strings: child_strings,
                origin,
            });
        }
    }

    #[inline]
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::Identifier(ident),
            field,
        );
    }

    #[inline]
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::from(expr),
            field,
        );
    }
}

/// Emit direct children for operator, container, and comprehension expressions.
fn emit_core_expr_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::ExprBoolOp(expr) = parent_ast {
        for val in &expr.values {
            sink.emit_expr(parent_ast, strings, origin, val, Field::Values);
        }
    } else if let AnyNodeRef::ExprNamed(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.target.as_ref(),
            Field::Target,
        );
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::ExprBinOp(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.left.as_ref(), Field::Left);
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.right.as_ref(),
            Field::Right,
        );
    } else if let AnyNodeRef::ExprUnaryOp(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.operand.as_ref(),
            Field::Operand,
        );
    } else if let AnyNodeRef::ExprLambda(expr) = parent_ast {
        if let Some(params) = &expr.parameters {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameters(params.as_ref()),
                Field::Args,
            );
        }
        sink.emit_expr(parent_ast, strings, origin, expr.body.as_ref(), Field::Body);
    } else if let AnyNodeRef::ExprIf(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.body.as_ref(), Field::Body);
        sink.emit_expr(parent_ast, strings, origin, expr.test.as_ref(), Field::Test);
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.orelse.as_ref(),
            Field::Orelse,
        );
    } else if let AnyNodeRef::ExprDict(expr) = parent_ast {
        for item in &expr.items {
            if let Some(key) = &item.key {
                sink.emit_expr(parent_ast, strings, origin, key, Field::Keys);
            }
            sink.emit_expr(parent_ast, strings, origin, &item.value, Field::Values);
        }
    } else if let AnyNodeRef::ExprSet(expr) = parent_ast {
        for elt in &expr.elts {
            sink.emit_expr(parent_ast, strings, origin, elt, Field::Elts);
        }
    } else if let AnyNodeRef::ExprList(expr) = parent_ast {
        for elt in &expr.elts {
            sink.emit_expr(parent_ast, strings, origin, elt, Field::Elts);
        }
    } else if let AnyNodeRef::ExprTuple(expr) = parent_ast {
        for elt in &expr.elts {
            sink.emit_expr(parent_ast, strings, origin, elt, Field::Elts);
        }
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct children for comprehensions, calls, member access, and slicing expressions.
fn emit_comp_and_access_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::ExprListComp(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.elt.as_ref(), Field::Elt);
        for clause in &expr.generators {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Comprehension(clause),
                Field::Generators,
            );
        }
    } else if let AnyNodeRef::ExprSetComp(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.elt.as_ref(), Field::Elt);
        for clause in &expr.generators {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Comprehension(clause),
                Field::Generators,
            );
        }
    } else if let AnyNodeRef::ExprGenerator(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.elt.as_ref(), Field::Elt);
        for clause in &expr.generators {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Comprehension(clause),
                Field::Generators,
            );
        }
    } else if let AnyNodeRef::ExprDictComp(expr) = parent_ast {
        if let Some(key) = &expr.key {
            sink.emit_expr(parent_ast, strings, origin, key.as_ref(), Field::Key);
            sink.emit_expr(
                parent_ast,
                strings,
                origin,
                expr.value.as_ref(),
                Field::Value,
            );
        } else {
            sink.emit_expr(parent_ast, strings, origin, expr.value.as_ref(), Field::Key);
        }
        for clause in &expr.generators {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Comprehension(clause),
                Field::Generators,
            );
        }
    } else if let AnyNodeRef::Comprehension(clause) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, &clause.target, Field::Target);
        sink.emit_expr(parent_ast, strings, origin, &clause.iter, Field::Iter);
        for cond in &clause.ifs {
            sink.emit_expr(parent_ast, strings, origin, cond, Field::Ifs);
        }
    } else {
        return emit_access_and_yield_children(parent_ast, strings, origin, sink);
    }
    Flag::Raised
}

/// Emit direct children for await/yield, compare, call, attribute, subscript, starred, and slice expressions.
fn emit_access_and_yield_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) -> Flag
where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::ExprAwait(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::ExprYield(expr) = parent_ast {
        if let Some(val) = &expr.value {
            sink.emit_expr(parent_ast, strings, origin, val.as_ref(), Field::Value);
        }
    } else if let AnyNodeRef::ExprYieldFrom(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::ExprCompare(expr) = parent_ast {
        if let Some((first, rest)) = expr.operands.split_first() {
            sink.emit_expr(parent_ast, strings, origin, first, Field::Left);
            for operand in rest {
                sink.emit_expr(parent_ast, strings, origin, operand, Field::Comparators);
            }
        }
    } else if let AnyNodeRef::ExprCall(expr) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, expr.func.as_ref(), Field::Func);
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::Arguments(&expr.arguments),
            Field::None,
        );
    } else if let AnyNodeRef::ExprAttribute(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
        sink.emit_ident(parent_ast, strings, origin, &expr.attr, Field::Attr);
    } else if let AnyNodeRef::ExprSubscript(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.slice.as_ref(),
            Field::Slice,
        );
    } else if let AnyNodeRef::ExprStarred(expr) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            expr.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::ExprSlice(expr) = parent_ast {
        if let Some(lower) = &expr.lower {
            sink.emit_expr(parent_ast, strings, origin, lower.as_ref(), Field::Lower);
        }
        if let Some(upper) = &expr.upper {
            sink.emit_expr(parent_ast, strings, origin, upper.as_ref(), Field::Upper);
        }
        if let Some(step) = &expr.step {
            sink.emit_expr(parent_ast, strings, origin, step.as_ref(), Field::Step);
        }
    } else {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Emit direct children for string/bytes/f-string/t-string literals and match patterns.
fn emit_string_and_pattern_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::ExprStringLiteral(expr) = parent_ast {
        for part in &expr.value {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::StringLiteral(part),
                Field::Value,
            );
        }
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = parent_ast {
        for part in &expr.value {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::BytesLiteral(part),
                Field::Value,
            );
        }
    } else if let AnyNodeRef::ExprFString(expr) = parent_ast {
        for part in &expr.value {
            match part {
                FStringPartRef::Literal(lit) => {
                    sink.emit(
                        parent_ast,
                        strings,
                        origin,
                        AnyNodeRef::StringLiteral(lit),
                        Field::Values,
                    );
                }
                FStringPartRef::FString(fstr) => {
                    sink.emit(
                        parent_ast,
                        strings,
                        origin,
                        AnyNodeRef::FString(fstr),
                        Field::None,
                    );
                }
            }
        }
    } else if let AnyNodeRef::ExprTString(expr) = parent_ast {
        for tstr in &expr.value {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::TString(tstr),
                Field::None,
            );
        }
    } else {
        emit_interpolated_and_pattern_children(parent_ast, strings, origin, sink);
    }
}

/// Emit interpolated string elements under `Field::Values`.
fn emit_interpolated_elements<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    elements: &'ast ruff_python_ast::InterpolatedStringElements,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    for element in elements {
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::from(element),
            Field::Values,
        );
    }
}

/// Emit direct children for interpolated string bodies, elements, and match patterns.
fn emit_interpolated_and_pattern_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::FString(expr) = parent_ast {
        emit_interpolated_elements(parent_ast, strings, origin, &expr.elements, sink);
    } else if let AnyNodeRef::TString(expr) = parent_ast {
        emit_interpolated_elements(parent_ast, strings, origin, &expr.elements, sink);
    } else if let AnyNodeRef::InterpolatedStringFormatSpec(expr) = parent_ast {
        emit_interpolated_elements(parent_ast, strings, origin, &expr.elements, sink);
    } else if let AnyNodeRef::InterpolatedElement(element) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            element.expression.as_ref(),
            Field::Value,
        );
        if let Some(spec) = &element.format_spec {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::InterpolatedStringFormatSpec(spec.as_ref()),
                Field::FormatSpec,
            );
        }
    } else {
        emit_pattern_children(parent_ast, strings, origin, sink);
    }
}

/// Emit direct children for structural pattern-matching AST nodes.
fn emit_pattern_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::PatternMatchValue(pat) = parent_ast {
        sink.emit_expr(
            parent_ast,
            strings,
            origin,
            pat.value.as_ref(),
            Field::Value,
        );
    } else if let AnyNodeRef::PatternMatchClass(pat) = parent_ast {
        sink.emit_expr(parent_ast, strings, origin, pat.cls.as_ref(), Field::Cls);
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::PatternArguments(&pat.arguments),
            Field::None,
        );
    } else if let AnyNodeRef::PatternArguments(args) = parent_ast {
        for item in args.iter_source_order() {
            match item {
                PatternOrKeyword::Pattern(pat) => {
                    sink.emit(
                        parent_ast,
                        strings,
                        origin,
                        AnyNodeRef::from(pat),
                        Field::Patterns,
                    );
                }
                PatternOrKeyword::Keyword(kw) => {
                    sink.emit(
                        parent_ast,
                        strings,
                        origin,
                        AnyNodeRef::PatternKeyword(kw),
                        Field::None,
                    );
                }
            }
        }
    } else if let AnyNodeRef::PatternKeyword(kw) = parent_ast {
        sink.emit_ident(parent_ast, strings, origin, &kw.attr, Field::KwdAttrs);
        sink.emit(
            parent_ast,
            strings,
            origin,
            AnyNodeRef::from(&kw.pattern),
            Field::KwdPatterns,
        );
    } else {
        emit_compound_pattern_children(parent_ast, strings, origin, sink);
    }
}

/// Emit direct children for sequence, mapping, or, as, and star match patterns.
fn emit_compound_pattern_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    if let AnyNodeRef::PatternMatchOr(pat) = parent_ast {
        for item in &pat.patterns {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(item),
                Field::Patterns,
            );
        }
    } else if let AnyNodeRef::PatternMatchSequence(pat) = parent_ast {
        for item in &pat.patterns {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(item),
                Field::Patterns,
            );
        }
    } else if let AnyNodeRef::PatternMatchMapping(pat) = parent_ast {
        let mut rest = pat.rest.as_ref();
        for (key, value) in pat.keys.iter().zip(&pat.patterns) {
            if let Some(rest_ident) = rest
                && rest_ident.start() < key.start()
            {
                sink.emit_ident(parent_ast, strings, origin, rest_ident, Field::Rest);
                rest = None;
            }
            sink.emit_expr(parent_ast, strings, origin, key, Field::Keys);
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(value),
                Field::Patterns,
            );
        }
        if let Some(rest_ident) = rest {
            sink.emit_ident(parent_ast, strings, origin, rest_ident, Field::Rest);
        }
    } else if let AnyNodeRef::PatternMatchAs(pat) = parent_ast {
        if let Some(inner) = &pat.pattern {
            sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(inner.as_ref()),
                Field::Pattern,
            );
        }
        if let Some(name) = &pat.name {
            sink.emit_ident(parent_ast, strings, origin, name, Field::Name);
        }
    } else if let AnyNodeRef::PatternMatchStar(pat) = parent_ast {
        if let Some(name) = &pat.name {
            sink.emit_ident(parent_ast, strings, origin, name, Field::Name);
        }
    } else {
        // Leaf or statement variants carry no expression/pattern children here.
    }
}

/// Direct children of Python expression, comprehension, string-part, and pattern AST nodes.
pub(super) fn emit_expr_and_pattern_children<'ast, S>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    origin: AnnotationOrigin,
    sink: &mut S,
) where
    S: ChildEmit<'ast>,
{
    if emit_core_expr_children(parent_ast, strings, origin, sink) == Flag::Raised {
        return;
    }
    if emit_comp_and_access_children(parent_ast, strings, origin, sink) == Flag::Raised {
        return;
    }
    emit_string_and_pattern_children(parent_ast, strings, origin, sink);
}
