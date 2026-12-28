//! Class-body duplicate member validation extracted from `early_syntax_expr`.

use super::super::super::schemas;
use super::super::early_syntax::{EarlySyntaxChecker, VisitTask};
use super::super::early_syntax_redecl::ScriptStrictness;
use crate::domain::nodes::types::Node;
use oxc_ast::AstKind;
use oxc_ast::ast::{ClassBody, ClassElement, MethodDefinitionKind};
use oxc_span::{GetSpan as _, Span};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use std::borrow::Cow;

/// Class member kind for ECMAScript/TypeScript duplicate-element validation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    /// Regular class method.
    Method,
    /// Class getter (`get foo()`).
    Getter,
    /// Class setter (`set foo(v)`).
    Setter,
    /// Class field property.
    Property,
    /// Auto-accessor property.
    Accessor,
}

impl MemberKind {
    /// Whether this member is a getter or setter accessor method.
    #[inline]
    const fn is_getter_or_setter(self) -> Flag {
        if matches!(self, Self::Getter | Self::Setter) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Recorded class element identity used to detect duplicate class members.
#[derive(Clone, Copy)]
struct RecordedElement {
    /// Key span reported on redeclaration.
    span: Span,
    /// Whether the element has the `static` modifier.
    is_static: Flag,
    /// Whether the element key is a `#private` identifier.
    is_private: Flag,
    /// Element kind (`Method`, `Getter`, `Setter`, `Property`, `Accessor`).
    kind: MemberKind,
}

/// Outcome of classifying one `ClassElement` for duplicate-member checking.
enum ClassifiedElement<'a> {
    /// Element does not participate in duplicate-member tracking (constructor, overload, index sig).
    Skip,
    /// Named element participating in duplicate-member tracking.
    Named(Cow<'a, str>, RecordedElement),
}

/// Extract the name and metadata of one `ClassElement` matching Oxc's `ClassTableBuilder`.
fn classify_class_element<'a>(elem: &'a ClassElement<'a>) -> ClassifiedElement<'a> {
    match elem {
        ClassElement::PropertyDefinition(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Property,
                    },
                )
            })
        }
        ClassElement::AccessorProperty(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Accessor,
                    },
                )
            })
        }
        ClassElement::MethodDefinition(method) => {
            if method.kind.is_constructor() || method.value.is_typescript_syntax() {
                return ClassifiedElement::Skip;
            }
            method.key.name().map_or(ClassifiedElement::Skip, |name| {
                let kind = match method.kind {
                    MethodDefinitionKind::Method | MethodDefinitionKind::Constructor => {
                        MemberKind::Method
                    }
                    MethodDefinitionKind::Get => MemberKind::Getter,
                    MethodDefinitionKind::Set => MemberKind::Setter,
                };
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: method.key.span(),
                        is_static: if method.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if method.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind,
                    },
                )
            })
        }
        ClassElement::StaticBlock(_) | ClassElement::TSIndexSignature(_) => ClassifiedElement::Skip,
    }
}

/// Wrapper around `EarlySyntaxChecker` for class-body validation and element queueing.
pub(in super::super) struct ClassBodyHelper<'c, 'a, 'out>(
    pub(in super::super) &'c mut EarlySyntaxChecker<'a, 'out>,
);

impl<'a> ClassBodyHelper<'_, 'a, '_> {
    /// Check `ClassBody` for duplicate private or TypeScript class elements matching Oxc semantics.
    pub(in super::super) fn check_class_body(&mut self, body: &ClassBody<'_>) {
        if body.body.len() < 2 {
            return;
        }
        let is_ts = self.0.source_type.is_typescript();
        let mut defined: FxHashMap<Cow<'_, str>, RecordedElement> =
            FxHashMap::with_capacity_and_hasher(body.body.len(), FxBuildHasher);
        for elem in &body.body {
            let ClassifiedElement::Named(name, cur) = classify_class_element(elem) else {
                continue;
            };
            if let Some(prev) = defined.insert(name, cur) {
                let pair_dup = cur.is_private == prev.is_private
                    && if cur.kind.is_getter_or_setter() == Flag::Raised
                        && prev.kind.is_getter_or_setter() == Flag::Raised
                    {
                        cur.kind == prev.kind || cur.is_static != prev.is_static
                    } else {
                        true
                    };
                let is_dup = if cur.is_private == Flag::Raised {
                    pair_dup
                } else if is_ts {
                    cur.is_static == prev.is_static && pair_dup
                } else {
                    false
                };
                if is_dup {
                    self.0.out.push(schemas::byte_span(prev.span));
                }
            }
        }
    }

    /// Push all executable class elements of `body` onto `self.0.stack` and record present kinds.
    pub(in super::super) fn push_class_elements(&mut self, body: &'a ClassBody<'a>) {
        for elem in body.body.iter().rev() {
            match elem {
                ClassElement::MethodDefinition(method) => {
                    self.0.present.mark(Node::MethodDefinition);
                    self.0
                        .stack
                        .push(VisitTask::Function(&method.value, ScriptStrictness::Strict));
                    if method.computed {
                        if let Some(key_expr) = method.key.as_expression() {
                            self.0
                                .stack
                                .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                        }
                    } else {
                        self.0.present.mark_non_computed_prop_key(&method.key);
                    }
                    if !method.decorators.is_empty() {
                        self.0.present.mark(Node::Decorator);
                    }
                    self.0
                        .push_decorators(&method.decorators, ScriptStrictness::Strict);
                }
                ClassElement::PropertyDefinition(prop) => {
                    if let Some(item) = prop.type_annotation.as_deref() {
                        self.0.present.mark_subtree(AstKind::TSTypeAnnotation(item));
                    }
                    self.0.present.mark(Node::PropertyDefinition);
                    if let Some(val) = &prop.value {
                        self.0
                            .stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                    if prop.computed {
                        if let Some(key_expr) = prop.key.as_expression() {
                            self.0
                                .stack
                                .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                        }
                    } else {
                        self.0.present.mark_non_computed_prop_key(&prop.key);
                    }
                    if !prop.decorators.is_empty() {
                        self.0.present.mark(Node::Decorator);
                    }
                    self.0
                        .push_decorators(&prop.decorators, ScriptStrictness::Strict);
                }
                ClassElement::AccessorProperty(prop) => {
                    if let Some(item) = prop.type_annotation.as_deref() {
                        self.0.present.mark_subtree(AstKind::TSTypeAnnotation(item));
                    }
                    self.0.present.mark(Node::AccessorProperty);
                    if let Some(val) = &prop.value {
                        self.0
                            .stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                    if prop.computed {
                        if let Some(key_expr) = prop.key.as_expression() {
                            self.0
                                .stack
                                .push(VisitTask::Expr(key_expr, ScriptStrictness::Strict));
                        }
                    } else {
                        self.0.present.mark_non_computed_prop_key(&prop.key);
                    }
                    if !prop.decorators.is_empty() {
                        self.0.present.mark(Node::Decorator);
                    }
                    self.0
                        .push_decorators(&prop.decorators, ScriptStrictness::Strict);
                }
                ClassElement::StaticBlock(block) => {
                    self.0.present.mark(Node::StaticBlock);
                    self.0.stack.push(VisitTask::StaticBlock(&block.body));
                }
                ClassElement::TSIndexSignature(sig) => {
                    self.0.present.mark_subtree(AstKind::TSIndexSignature(sig));
                }
            }
        }
    }
}
