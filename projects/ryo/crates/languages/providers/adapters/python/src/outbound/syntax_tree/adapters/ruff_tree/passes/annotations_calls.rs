//! PEP 484 / 589 / 612 / 646 typing-call forward-reference annotation extractors.

use super::super::constants::{
    KW_BOUND, KW_CLOSED, KW_DEFAULT, KW_FIELDS, KW_TOTAL, TYPING_CAST, TYPING_NAMED_TUPLE,
    TYPING_NEW_TYPE, TYPING_PARAM_SPEC, TYPING_TYPE_ALIAS_TYPE, TYPING_TYPE_VAR,
    TYPING_TYPE_VAR_TUPLE, TYPING_TYPED_DICT,
};
use super::annotations_parse::{self, AnnotationCollector, TrailingName};
use ruff_python_ast::{Expr, ExprCall};

impl AnnotationCollector<'_, '_> {
    /// Inspect typing helper calls whose arguments carry PEP 484 forward-reference annotations.
    pub(super) fn visit_typing_call(&mut self, call: &ExprCall) {
        let TrailingName::Named(callee) = annotations_parse::trailing_name(&call.func) else {
            return;
        };
        if callee.0 == TYPING_CAST {
            if let Some(first) = call.arguments.args.first() {
                self.visit_main_ann(first);
            }
        } else if callee.0 == TYPING_TYPE_ALIAS_TYPE || callee.0 == TYPING_NEW_TYPE {
            if let Some(second) = call.arguments.args.get(1) {
                self.visit_main_ann(second);
            }
        } else if callee.0 == TYPING_TYPE_VAR {
            for constraint in call.arguments.args.iter().skip(1) {
                self.visit_main_ann(constraint);
            }
            for kw in &call.arguments.keywords {
                if kw
                    .arg
                    .as_ref()
                    .is_some_and(|name| name.as_str() == KW_BOUND || name.as_str() == KW_DEFAULT)
                {
                    self.visit_main_ann(&kw.value);
                }
            }
        } else if callee.0 == TYPING_PARAM_SPEC || callee.0 == TYPING_TYPE_VAR_TUPLE {
            for kw in &call.arguments.keywords {
                if kw
                    .arg
                    .as_ref()
                    .is_some_and(|name| name.as_str() == KW_DEFAULT)
                {
                    self.visit_main_ann(&kw.value);
                }
            }
        } else if callee.0 == TYPING_NAMED_TUPLE {
            self.visit_named_tuple_call(call);
        } else if callee.0 == TYPING_TYPED_DICT {
            self.visit_typed_dict_call(call);
        } else {
            // Non-typing helper calls do not carry forward-reference annotations.
        }
    }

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
                    self.visit_main_ann(ty);
                }
            }
        }
        for kw in &call.arguments.keywords {
            if kw
                .arg
                .as_ref()
                .is_some_and(|name| name.as_str() != KW_FIELDS)
            {
                self.visit_main_ann(&kw.value);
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
                self.visit_main_ann(&item.value);
            }
        }
        for kw in &call.arguments.keywords {
            if kw.arg.as_ref().is_some_and(|name| {
                let key = name.as_str();
                key != KW_FIELDS && key != KW_TOTAL && key != KW_CLOSED
            }) {
                self.visit_main_ann(&kw.value);
            }
        }
    }
}
