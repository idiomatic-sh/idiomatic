//! Zero-alloc direct child enumeration for Python expression and pattern AST nodes.

use super::super::types::{AnnotationOrigin, ChildFilter, ParentNode, PyNode, StringContext};
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, FStringPartRef, PatternOrKeyword};
use ruff_text_size::Ranged as _;
use ryo_language::{FieldCode, Flag};

/// Emit one direct child production into `out` when accepted by `filter`.
#[inline]
pub(super) fn push_child_if<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    child_strings: StringContext,
    filter: ChildFilter,
    ast: AnyNodeRef<'ast>,
    field: Field,
    out: &mut Vec<PyNode<'ast>>,
) {
    let field_code = FieldCode::from(field);
    let emit = match filter {
        ChildFilter::All => Flag::Raised,
        ChildFilter::Only(wanted) => {
            if field_code == wanted {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    };
    if emit == Flag::Raised {
        out.push(PyNode {
            ast,
            parent: ParentNode::Node(parent_ast),
            field,
            field_code,
            strings: child_strings,
            origin: AnnotationOrigin::Main,
        });
    }
}

/// Direct children of any Python expression node.
pub(super) fn push_expr_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    push_expr_collection_children(parent_ast, strings, filter, out);
    push_comp_children(parent_ast, strings, filter, out);
    push_expr_access_and_string_children(parent_ast, strings, filter, out);
}

/// Direct children of operators, conditionals, and collection literals.
fn push_expr_collection_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::ExprBoolOp(expr) = parent_ast {
        for val in &expr.values {
            push(AnyNodeRef::from(val), Field::Values);
        }
    } else if let AnyNodeRef::ExprNamed(expr) = parent_ast {
        push(AnyNodeRef::from(expr.target.as_ref()), Field::Target);
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::ExprBinOp(expr) = parent_ast {
        push(AnyNodeRef::from(expr.left.as_ref()), Field::Left);
        push(AnyNodeRef::from(expr.right.as_ref()), Field::Right);
    } else if let AnyNodeRef::ExprUnaryOp(expr) = parent_ast {
        push(AnyNodeRef::from(expr.operand.as_ref()), Field::Operand);
    } else if let AnyNodeRef::ExprLambda(expr) = parent_ast {
        if let Some(params) = &expr.parameters {
            push(AnyNodeRef::Parameters(params.as_ref()), Field::Args);
        }
        push(AnyNodeRef::from(expr.body.as_ref()), Field::Body);
    } else if let AnyNodeRef::ExprIf(expr) = parent_ast {
        push(AnyNodeRef::from(expr.body.as_ref()), Field::Body);
        push(AnyNodeRef::from(expr.test.as_ref()), Field::Test);
        push(AnyNodeRef::from(expr.orelse.as_ref()), Field::Orelse);
    } else if let AnyNodeRef::ExprDict(expr) = parent_ast {
        for item in &expr.items {
            if let Some(key) = &item.key {
                push(AnyNodeRef::from(key), Field::Keys);
            }
            push(AnyNodeRef::from(&item.value), Field::Values);
        }
    } else if let AnyNodeRef::ExprSet(expr) = parent_ast {
        for elt in &expr.elts {
            push(AnyNodeRef::from(elt), Field::Elts);
        }
    } else if let AnyNodeRef::ExprList(expr) = parent_ast {
        for elt in &expr.elts {
            push(AnyNodeRef::from(elt), Field::Elts);
        }
    } else if let AnyNodeRef::ExprTuple(expr) = parent_ast {
        for elt in &expr.elts {
            push(AnyNodeRef::from(elt), Field::Elts);
        }
    } else {
        // Other expression variants handled by sibling helpers.
    }
}

/// Direct children of comprehensions and comprehension clauses.
pub(super) fn push_comp_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::ExprListComp(expr) = parent_ast {
        push(AnyNodeRef::from(expr.elt.as_ref()), Field::Elt);
        for clause in &expr.generators {
            push(AnyNodeRef::Comprehension(clause), Field::Generators);
        }
    } else if let AnyNodeRef::ExprSetComp(expr) = parent_ast {
        push(AnyNodeRef::from(expr.elt.as_ref()), Field::Elt);
        for clause in &expr.generators {
            push(AnyNodeRef::Comprehension(clause), Field::Generators);
        }
    } else if let AnyNodeRef::ExprGenerator(expr) = parent_ast {
        push(AnyNodeRef::from(expr.elt.as_ref()), Field::Elt);
        for clause in &expr.generators {
            push(AnyNodeRef::Comprehension(clause), Field::Generators);
        }
    } else if let AnyNodeRef::ExprDictComp(expr) = parent_ast {
        if let Some(key) = &expr.key {
            push(AnyNodeRef::from(key.as_ref()), Field::Key);
            push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
        } else {
            push(AnyNodeRef::from(expr.value.as_ref()), Field::Key);
        }
        for clause in &expr.generators {
            push(AnyNodeRef::Comprehension(clause), Field::Generators);
        }
    } else if let AnyNodeRef::Comprehension(clause) = parent_ast {
        push(AnyNodeRef::from(&clause.target), Field::Target);
        push(AnyNodeRef::from(&clause.iter), Field::Iter);
        for cond in &clause.ifs {
            push(AnyNodeRef::from(cond), Field::Ifs);
        }
    } else {
        // Other nodes handled by sibling helpers.
    }
}

/// Direct children of coroutines, calls, accesses, slices, and string/f-string/t-string expressions.
fn push_expr_access_and_string_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::ExprAwait(expr) = parent_ast {
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::ExprYield(expr) = parent_ast {
        if let Some(val) = &expr.value {
            push(AnyNodeRef::from(val.as_ref()), Field::Value);
        }
    } else if let AnyNodeRef::ExprYieldFrom(expr) = parent_ast {
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::ExprCompare(expr) = parent_ast {
        if let Some((first, rest)) = expr.operands.split_first() {
            push(AnyNodeRef::from(first), Field::Left);
            for operand in rest {
                push(AnyNodeRef::from(operand), Field::Comparators);
            }
        }
    } else if let AnyNodeRef::ExprCall(expr) = parent_ast {
        push(AnyNodeRef::from(expr.func.as_ref()), Field::Func);
        push(AnyNodeRef::Arguments(&expr.arguments), Field::None);
    } else if let AnyNodeRef::ExprAttribute(expr) = parent_ast {
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
        push(AnyNodeRef::Identifier(&expr.attr), Field::Attr);
    } else if let AnyNodeRef::ExprSubscript(expr) = parent_ast {
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
        push(AnyNodeRef::from(expr.slice.as_ref()), Field::Slice);
    } else if let AnyNodeRef::ExprStarred(expr) = parent_ast {
        push(AnyNodeRef::from(expr.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::ExprSlice(expr) = parent_ast {
        if let Some(lower) = &expr.lower {
            push(AnyNodeRef::from(lower.as_ref()), Field::Lower);
        }
        if let Some(upper) = &expr.upper {
            push(AnyNodeRef::from(upper.as_ref()), Field::Upper);
        }
        if let Some(step) = &expr.step {
            push(AnyNodeRef::from(step.as_ref()), Field::Step);
        }
    } else {
        push_string_part_children(parent_ast, strings, filter, out);
    }
}

/// Direct children of string, bytes, f-string, and t-string AST nodes.
pub(super) fn push_string_part_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::ExprStringLiteral(expr) = parent_ast {
        for part in &expr.value {
            push(AnyNodeRef::StringLiteral(part), Field::Value);
        }
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = parent_ast {
        for part in &expr.value {
            push(AnyNodeRef::BytesLiteral(part), Field::Value);
        }
    } else if let AnyNodeRef::ExprFString(expr) = parent_ast {
        for part in &expr.value {
            match part {
                FStringPartRef::Literal(lit) => {
                    push(AnyNodeRef::StringLiteral(lit), Field::Values);
                }
                FStringPartRef::FString(fstr) => push(AnyNodeRef::FString(fstr), Field::None),
            }
        }
    } else if let AnyNodeRef::ExprTString(expr) = parent_ast {
        for tstr in &expr.value {
            push(AnyNodeRef::TString(tstr), Field::None);
        }
    } else if let AnyNodeRef::FString(expr) = parent_ast {
        for element in &expr.elements {
            push(AnyNodeRef::from(element), Field::Values);
        }
    } else if let AnyNodeRef::TString(expr) = parent_ast {
        for element in &expr.elements {
            push(AnyNodeRef::from(element), Field::Values);
        }
    } else if let AnyNodeRef::InterpolatedStringFormatSpec(expr) = parent_ast {
        for element in &expr.elements {
            push(AnyNodeRef::from(element), Field::Values);
        }
    } else if let AnyNodeRef::InterpolatedElement(element) = parent_ast {
        push(AnyNodeRef::from(element.expression.as_ref()), Field::Value);
        if let Some(spec) = &element.format_spec {
            push(
                AnyNodeRef::InterpolatedStringFormatSpec(spec.as_ref()),
                Field::FormatSpec,
            );
        }
    } else {
        // Non-string expressions handled above.
    }
}

/// Direct children of `match ... case` pattern AST nodes.
pub(super) fn push_pattern_children<'ast>(
    parent_ast: AnyNodeRef<'ast>,
    strings: StringContext,
    filter: ChildFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut push = |ast: AnyNodeRef<'ast>, field: Field| {
        push_child_if(parent_ast, strings, filter, ast, field, out);
    };
    if let AnyNodeRef::PatternMatchValue(pat) = parent_ast {
        push(AnyNodeRef::from(pat.value.as_ref()), Field::Value);
    } else if let AnyNodeRef::PatternMatchClass(pat) = parent_ast {
        push(AnyNodeRef::from(pat.cls.as_ref()), Field::Cls);
        push(AnyNodeRef::PatternArguments(&pat.arguments), Field::None);
    } else if let AnyNodeRef::PatternArguments(args) = parent_ast {
        for item in args.iter_source_order() {
            match item {
                PatternOrKeyword::Pattern(pat) => push(AnyNodeRef::from(pat), Field::Patterns),
                PatternOrKeyword::Keyword(kw) => push(AnyNodeRef::PatternKeyword(kw), Field::None),
            }
        }
    } else if let AnyNodeRef::PatternKeyword(kw) = parent_ast {
        push(AnyNodeRef::Identifier(&kw.attr), Field::KwdAttrs);
        push(AnyNodeRef::from(&kw.pattern), Field::KwdPatterns);
    } else if let AnyNodeRef::PatternMatchOr(pat) = parent_ast {
        for item in &pat.patterns {
            push(AnyNodeRef::from(item), Field::Patterns);
        }
    } else if let AnyNodeRef::PatternMatchSequence(pat) = parent_ast {
        for item in &pat.patterns {
            push(AnyNodeRef::from(item), Field::Patterns);
        }
    } else if let AnyNodeRef::PatternMatchMapping(pat) = parent_ast {
        let mut rest = pat.rest.as_ref();
        for (key, value) in pat.keys.iter().zip(&pat.patterns) {
            if let Some(rest_ident) = rest
                && rest_ident.start() < key.start()
            {
                push(AnyNodeRef::Identifier(rest_ident), Field::Rest);
                rest = None;
            }
            push(AnyNodeRef::from(key), Field::Keys);
            push(AnyNodeRef::from(value), Field::Patterns);
        }
        if let Some(rest_ident) = rest {
            push(AnyNodeRef::Identifier(rest_ident), Field::Rest);
        }
    } else if let AnyNodeRef::PatternMatchAs(pat) = parent_ast {
        if let Some(inner) = &pat.pattern {
            push(AnyNodeRef::from(inner.as_ref()), Field::Pattern);
        }
        if let Some(name) = &pat.name {
            push(AnyNodeRef::Identifier(name), Field::Name);
        }
    } else if let AnyNodeRef::PatternMatchStar(pat) = parent_ast {
        if let Some(name) = &pat.name {
            push(AnyNodeRef::Identifier(name), Field::Name);
        }
    } else {
        // Non-pattern nodes handled by sibling helpers.
    }
}
