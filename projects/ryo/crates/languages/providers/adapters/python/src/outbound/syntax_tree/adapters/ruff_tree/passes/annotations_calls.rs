//! PEP 484 / 589 / 612 / 646 typing-call forward-reference annotation extractors.

use super::super::constants::{
    KW_BOUND, KW_CLOSED, KW_DEFAULT, KW_FIELDS, KW_TOTAL, TYPING_CAST, TYPING_NAMED_TUPLE,
    TYPING_NEW_TYPE, TYPING_PARAM_SPEC, TYPING_TYPE_ALIAS_TYPE, TYPING_TYPE_VAR,
    TYPING_TYPE_VAR_TUPLE, TYPING_TYPED_DICT,
};
use super::super::types::{AnnotationOrigin, SourceText, StringAnnotations};
use super::annotations::{self, NestingDepth, OuterSpan, TrailingName};
use ruff_python_ast::{Expr, ExprCall};

/// Stateful visitor recording forward-reference annotations extracted from typing helper calls.
struct TypingCallVisitor<'a, 'src> {
    /// Source buffer of the module being analyzed.
    source: SourceText<'src>,
    /// Output annotation table receiving parsed stringized annotations.
    out: &'a mut StringAnnotations,
}

impl TypingCallVisitor<'_, '_> {
    /// Extract stringized field type annotations from functional `NamedTuple(name, fields, **kw)`.
    fn visit_named_tuple_call(&mut self, call: &ExprCall) {
        let fields_arg = call.arguments.args.get(1).or_else(|| {
            call.arguments
                .keywords
                .iter()
                .find(|kw| {
                    kw.arg
                        .as_ref()
                        .is_some_and(|name| name.as_str() == KW_FIELDS)
                })
                .map(|kw| &kw.value)
        });
        if let Some(fields_expr) = fields_arg {
            let pairs: &[Expr] = if let Expr::List(list) = fields_expr {
                &list.elts
            } else if let Expr::Tuple(tup) = fields_expr {
                &tup.elts
            } else {
                &[]
            };
            for pair in pairs {
                let field_ty = if let Expr::Tuple(tup) = pair {
                    tup.elts.get(1)
                } else if let Expr::List(list) = pair {
                    list.elts.get(1)
                } else {
                    None
                };
                if let Some(ty) = field_ty {
                    annotations::visit_ann_expr(
                        ty,
                        self.source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        self.out,
                    );
                }
            }
        }
        for kw in &call.arguments.keywords {
            if kw
                .arg
                .as_ref()
                .is_some_and(|name| name.as_str() != KW_FIELDS)
            {
                annotations::visit_ann_expr(
                    &kw.value,
                    self.source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    self.out,
                );
            }
        }
    }

    /// Extract stringized field type annotations from functional `TypedDict(name, fields, **kw)`.
    fn visit_typed_dict_call(&mut self, call: &ExprCall) {
        let fields_arg = call.arguments.args.get(1).or_else(|| {
            call.arguments
                .keywords
                .iter()
                .find(|kw| {
                    kw.arg
                        .as_ref()
                        .is_some_and(|name| name.as_str() == KW_FIELDS)
                })
                .map(|kw| &kw.value)
        });
        if let Some(Expr::Dict(dict)) = fields_arg {
            for item in &dict.items {
                annotations::visit_ann_expr(
                    &item.value,
                    self.source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    self.out,
                );
            }
        }
        for kw in &call.arguments.keywords {
            if kw.arg.as_ref().is_some_and(|name| {
                let key = name.as_str();
                key != KW_FIELDS && key != KW_TOTAL && key != KW_CLOSED
            }) {
                annotations::visit_ann_expr(
                    &kw.value,
                    self.source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    self.out,
                );
            }
        }
    }
}

/// Inspect typing helper calls whose arguments carry PEP 484 forward-reference annotations.
pub(super) fn visit_typing_call(
    call: &ExprCall,
    source: SourceText<'_>,
    out: &mut StringAnnotations,
) {
    let TrailingName::Named(callee) = annotations::trailing_name(&call.func) else {
        return;
    };
    if callee.0 == TYPING_CAST {
        if let Some(first) = call.arguments.args.first() {
            annotations::visit_ann_expr(
                first,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
    } else if callee.0 == TYPING_TYPE_ALIAS_TYPE || callee.0 == TYPING_NEW_TYPE {
        if let Some(second) = call.arguments.args.get(1) {
            annotations::visit_ann_expr(
                second,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
    } else if callee.0 == TYPING_TYPE_VAR {
        for constraint in call.arguments.args.iter().skip(1) {
            annotations::visit_ann_expr(
                constraint,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        for kw in &call.arguments.keywords {
            if kw
                .arg
                .as_ref()
                .is_some_and(|name| name.as_str() == KW_BOUND || name.as_str() == KW_DEFAULT)
            {
                annotations::visit_ann_expr(
                    &kw.value,
                    source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    out,
                );
            }
        }
    } else if callee.0 == TYPING_PARAM_SPEC || callee.0 == TYPING_TYPE_VAR_TUPLE {
        for kw in &call.arguments.keywords {
            if kw
                .arg
                .as_ref()
                .is_some_and(|name| name.as_str() == KW_DEFAULT)
            {
                annotations::visit_ann_expr(
                    &kw.value,
                    source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    out,
                );
            }
        }
    } else if callee.0 == TYPING_NAMED_TUPLE {
        let mut visitor = TypingCallVisitor { source, out };
        visitor.visit_named_tuple_call(call);
    } else if callee.0 == TYPING_TYPED_DICT {
        let mut visitor = TypingCallVisitor { source, out };
        visitor.visit_typed_dict_call(call);
    } else {
        // Non-typing helper calls do not carry forward-reference annotations.
    }
}
