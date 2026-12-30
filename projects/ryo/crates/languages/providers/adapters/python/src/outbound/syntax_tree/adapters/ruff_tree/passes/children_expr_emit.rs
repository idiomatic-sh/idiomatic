//! Direct child emission for Python core, comprehension, and access/yield expressions.

use super::super::types::{AnnotationOrigin, KnownEmit, StringContext};
use super::children_expr::ChildSink;
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::AnyNodeRef;
use ryo_language::Flag;

/// Cohesive parent context paired with a child sink for expression child emission.
pub(super) struct ChildEmitCtx<'sink, 'buf, 'ast> {
    /// Owning parent AST node whose direct children are being emitted.
    pub(super) parent_ast: AnyNodeRef<'ast>,
    /// Inherited string interpolation context.
    pub(super) strings: StringContext,
    /// Owning main module or parsed PEP 484 stringized annotation.
    pub(super) origin: AnnotationOrigin,
    /// Destination child sink.
    pub(super) sink: &'sink mut ChildSink<'buf, 'ast>,
}

impl ChildEmitCtx<'_, '_, '_> {
    /// Emit direct children for operator, container, and conditional expressions.
    fn emit_core_expr_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ExprBoolOp(expr) = p {
            for item in &expr.values {
                self.sink.emit_expr(p, s, o, item, Field::Values);
            }
        } else if let AnyNodeRef::ExprNamed(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.target.as_ref(), Field::Target);
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::ExprBinOp(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.left.as_ref(), Field::Left);
            self.sink
                .emit_expr(p, s, o, expr.right.as_ref(), Field::Right);
        } else if let AnyNodeRef::ExprUnaryOp(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.operand.as_ref(), Field::Operand);
        } else if let AnyNodeRef::ExprLambda(expr) = p {
            if let Some(params) = &expr.parameters {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::Parameters(params.as_ref()),
                    Field::Args,
                );
            }
            self.sink
                .emit_expr(p, s, o, expr.body.as_ref(), Field::Body);
        } else if let AnyNodeRef::ExprIf(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.body.as_ref(), Field::Body);
            self.sink
                .emit_expr(p, s, o, expr.test.as_ref(), Field::Test);
            self.sink
                .emit_expr(p, s, o, expr.orelse.as_ref(), Field::Orelse);
        } else if let AnyNodeRef::ExprDict(expr) = p {
            for item in &expr.items {
                if let Some(key) = &item.key {
                    self.sink.emit_expr(p, s, o, key, Field::Keys);
                }
                self.sink.emit_expr(p, s, o, &item.value, Field::Values);
            }
        } else if let AnyNodeRef::ExprSet(expr) = p {
            for item in &expr.elts {
                self.sink.emit_expr(p, s, o, item, Field::Elts);
            }
        } else if let AnyNodeRef::ExprList(expr) = p {
            for item in &expr.elts {
                self.sink.emit_expr(p, s, o, item, Field::Elts);
            }
        } else if let AnyNodeRef::ExprTuple(expr) = p {
            for item in &expr.elts {
                self.sink.emit_expr(p, s, o, item, Field::Elts);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for comprehensions and generator expressions.
    fn emit_comp_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ExprListComp(expr) = p {
            self.sink.emit_expr(p, s, o, expr.elt.as_ref(), Field::Elt);
            for clause in &expr.generators {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::Comprehension(clause),
                    Field::Generators,
                );
            }
        } else if let AnyNodeRef::ExprSetComp(expr) = p {
            self.sink.emit_expr(p, s, o, expr.elt.as_ref(), Field::Elt);
            for clause in &expr.generators {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::Comprehension(clause),
                    Field::Generators,
                );
            }
        } else if let AnyNodeRef::ExprGenerator(expr) = p {
            self.sink.emit_expr(p, s, o, expr.elt.as_ref(), Field::Elt);
            for clause in &expr.generators {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::Comprehension(clause),
                    Field::Generators,
                );
            }
        } else if let AnyNodeRef::ExprDictComp(expr) = p {
            if let Some(key) = &expr.key {
                self.sink.emit_expr(p, s, o, key.as_ref(), Field::Key);
                self.sink
                    .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
            } else {
                self.sink
                    .emit_expr(p, s, o, expr.value.as_ref(), Field::Key);
            }
            for clause in &expr.generators {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::Comprehension(clause),
                    Field::Generators,
                );
            }
        } else if let AnyNodeRef::Comprehension(clause) = p {
            self.sink.emit_expr(p, s, o, &clause.target, Field::Target);
            self.sink.emit_expr(p, s, o, &clause.iter, Field::Iter);
            for cond in &clause.ifs {
                self.sink.emit_expr(p, s, o, cond, Field::Ifs);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for await/yield, compare, call, attribute, subscript, starred, and slice expressions.
    fn emit_access_and_yield_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ExprAwait(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::ExprYield(expr) = p {
            if let Some(val) = &expr.value {
                self.sink.emit_expr(p, s, o, val.as_ref(), Field::Value);
            }
        } else if let AnyNodeRef::ExprYieldFrom(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::ExprCompare(expr) = p {
            if let Some((first, rest)) = expr.operands.split_first() {
                self.sink.emit_expr(p, s, o, first, Field::Left);
                for operand in rest {
                    self.sink.emit_expr(p, s, o, operand, Field::Comparators);
                }
            }
        } else if let AnyNodeRef::ExprCall(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.func.as_ref(), Field::Func);
            self.sink.emit_known(KnownEmit {
                parent_ast: p,
                child_strings: s,
                origin: o,
                ast: AnyNodeRef::Arguments(&expr.arguments),
                field: Field::None,
                kind: const { syntax_types::kind_bits(Kind::Extra(Extra::CallArguments)) },
                leaf: Flag::Lowered,
            });
        } else if let AnyNodeRef::ExprAttribute(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
            self.sink.emit_ident(p, s, o, &expr.attr, Field::Attr);
        } else if let AnyNodeRef::ExprSubscript(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
            self.sink
                .emit_expr(p, s, o, expr.slice.as_ref(), Field::Slice);
        } else if let AnyNodeRef::ExprStarred(expr) = p {
            self.sink
                .emit_expr(p, s, o, expr.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::ExprSlice(expr) = p {
            if let Some(lower) = &expr.lower {
                self.sink.emit_expr(p, s, o, lower.as_ref(), Field::Lower);
            }
            if let Some(upper) = &expr.upper {
                self.sink.emit_expr(p, s, o, upper.as_ref(), Field::Upper);
            }
            if let Some(step) = &expr.step {
                self.sink.emit_expr(p, s, o, step.as_ref(), Field::Step);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for core, comprehension, and access/yield expressions.
    pub(super) fn emit_expr_children(&mut self) -> Flag {
        if self.emit_core_expr_children() == Flag::Raised
            || self.emit_comp_children() == Flag::Raised
            || self.emit_access_and_yield_children() == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}
