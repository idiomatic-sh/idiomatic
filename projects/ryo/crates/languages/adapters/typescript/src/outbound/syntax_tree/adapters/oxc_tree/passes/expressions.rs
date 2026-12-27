//! Live-AST expression purity, canonical `ExpressionKey`, `StaticName`, and numeric literal facts.

pub(in super::super) use super::expressions_key::expression_key_with;

use super::super::constants::{LITERAL_FALSE, LITERAL_NULL, LITERAL_TRUE};
use super::super::schemas;
use super::super::types::{
    ImportExportName, ImportTable, ImportTarget, LexicalContext, ModuleSpecId, NodeForm,
    OxcExpressionEffect, OxcKind, OxcNode, SourceText, StaticNameBytes, TagBits,
};
use super::children;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ClassElement, Decorator, Expression, ImportDeclarationSpecifier, Program, PropertyKey,
    Statement, UnaryOperator,
};
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag, Offset, SyntaxProperty};

/// Build a temporary `OxcNode` wrapper for traversing a live `AstKind`.
pub(super) fn wrap_ast_node(kind: AstKind<'_>) -> OxcNode<'_> {
    let node = match schemas::map_node_kind(kind) {
        NodeForm::Emit(emitted) => emitted,
        NodeForm::Transparent => Node::Identifier,
    };
    OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field: FieldCode::from(Field::None),
        span: schemas::byte_span(kind.span()),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Lowered,
        sib_edges: SiblingEdges::Both,
    }
}

/// Terminal vs composite classification inside the single canonical expression-effect evaluator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectClass {
    /// Leaf expression guaranteed free of observable evaluation side effects.
    TerminalPure,
    /// Expression directly triggering observable evaluation side effects.
    TerminalObservable,
    /// Composite expression whose effect depends on child evaluation (memoized in `pure_cache`).
    Composite,
}

/// Classify terminal expression-effect cases in O(1) inside the canonical evaluator.
#[inline]
fn classify_effect(kind: AstKind<'_>) -> EffectClass {
    if matches!(
        kind,
        AstKind::IdentifierReference(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::ThisExpression(_)
            | AstKind::Super(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::Function(_)
            | AstKind::TemplateElement(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::IdentifierName(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::ImportMeta(_)
            | AstKind::NewTarget(_)
    ) {
        EffectClass::TerminalPure
    } else if matches!(
        kind,
        AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::TaggedTemplateExpression(_)
            | AstKind::ImportExpression(_)
    ) || matches!(kind, AstKind::UnaryExpression(expr) if expr.operator == UnaryOperator::Delete)
    {
        EffectClass::TerminalObservable
    } else {
        EffectClass::Composite
    }
}

/// Explicit stack frame for iterative memoized `expression_effect` evaluation.
enum EffectTask<'ast> {
    /// Evaluate a native `AstKind`.
    Kind(AstKind<'ast>),
    /// Evaluate an `OxcNode` (native or synthetic).
    Node(OxcNode<'ast>),
    /// Remaining decorators slice evaluated left-to-right.
    Decorators(&'ast [Decorator<'ast>]),
    /// Remaining class body elements evaluated left-to-right.
    ClassElements(&'ast [ClassElement<'ast>]),
    /// Remaining children stored in `scratch[start..end]`, starting at `cursor`.
    ScratchRange {
        /// Base offset to truncate `scratch` back to once finished.
        start: usize,
        /// Next child index in `scratch` to evaluate.
        cursor: usize,
        /// Exclusive end offset in `scratch`.
        end: usize,
    },
    /// All children of composite node `Address` completed pure; record `Pure` in cache.
    FinishComposite(Address),
}

/// Push a computed `PropertyKey` expression onto the iterative effect evaluation stack.
fn push_property_key_effect<'ast>(key: &'ast PropertyKey<'ast>, stack: &mut Vec<EffectTask<'ast>>) {
    if matches!(
        key,
        PropertyKey::StaticIdentifier(_) | PropertyKey::PrivateIdentifier(_)
    ) {
        return;
    }
    if let Some(expr) = key.as_expression() {
        stack.push(EffectTask::Kind(AstKind::from_expression(
            expr.without_parentheses(),
        )));
    }
}

/// Push one `ClassElement`'s effectful subexpressions onto the iterative stack in evaluation order.
fn push_class_element_effect<'ast>(
    elem: &'ast ClassElement<'ast>,
    stack: &mut Vec<EffectTask<'ast>>,
) {
    match elem {
        ClassElement::StaticBlock(block) => {
            stack.push(EffectTask::Kind(AstKind::StaticBlock(block)));
        }
        ClassElement::MethodDefinition(method) => {
            if method.computed {
                push_property_key_effect(&method.key, stack);
            }
            if !method.decorators.is_empty() {
                stack.push(EffectTask::Decorators(&method.decorators));
            }
        }
        ClassElement::PropertyDefinition(prop) => {
            if prop.r#static
                && let Some(val) = &prop.value
            {
                stack.push(EffectTask::Kind(AstKind::from_expression(
                    val.without_parentheses(),
                )));
            }
            if prop.computed {
                push_property_key_effect(&prop.key, stack);
            }
            if !prop.decorators.is_empty() {
                stack.push(EffectTask::Decorators(&prop.decorators));
            }
        }
        ClassElement::AccessorProperty(prop) => {
            if prop.r#static
                && let Some(val) = &prop.value
            {
                stack.push(EffectTask::Kind(AstKind::from_expression(
                    val.without_parentheses(),
                )));
            }
            if prop.computed {
                push_property_key_effect(&prop.key, stack);
            }
            if !prop.decorators.is_empty() {
                stack.push(EffectTask::Decorators(&prop.decorators));
            }
        }
        ClassElement::TSIndexSignature(_) => {}
    }
}

/// Outcome of stepping one native `AstKind` inside `expression_effect`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectStep {
    /// Continue draining the iterative worklist stack.
    Continue,
    /// An observable side effect was encountered; short-circuit the worklist.
    Observable,
}

/// Evaluate one native `AstKind` step, pushing composite children onto `stack`.
fn step_effect_kind<'ast>(
    kind: AstKind<'ast>,
    len: Offset,
    pure_cache: &FxHashMap<Address, OxcExpressionEffect>,
    scratch: &mut Vec<OxcNode<'ast>>,
    stack: &mut Vec<EffectTask<'ast>>,
) -> EffectStep {
    match classify_effect(kind) {
        EffectClass::TerminalPure => return EffectStep::Continue,
        EffectClass::TerminalObservable => return EffectStep::Observable,
        EffectClass::Composite => {}
    }
    let addr = kind.address();
    if let Some(&cached) = pure_cache.get(&addr) {
        return if cached == OxcExpressionEffect::Observable {
            EffectStep::Observable
        } else {
            EffectStep::Continue
        };
    }
    stack.push(EffectTask::FinishComposite(addr));
    if let AstKind::Class(class) = kind {
        if !class.body.body.is_empty() {
            stack.push(EffectTask::ClassElements(&class.body.body));
        }
        if let Some(super_class) = &class.super_class {
            stack.push(EffectTask::Kind(AstKind::from_expression(
                super_class.without_parentheses(),
            )));
        }
        if !class.decorators.is_empty() {
            stack.push(EffectTask::Decorators(&class.decorators));
        }
    } else if let AstKind::ParenthesizedExpression(paren) = kind {
        let expr = paren.expression.without_parentheses();
        stack.push(EffectTask::Kind(AstKind::from_expression(expr)));
    } else {
        let start = scratch.len();
        children::push_children(wrap_ast_node(kind), len, scratch);
        let end = scratch.len();
        if start < end {
            stack.push(EffectTask::ScratchRange {
                start,
                cursor: start,
                end,
            });
        }
    }
    EffectStep::Continue
}

/// Single canonical iterative memoized `OxcExpressionEffect` evaluator over a live Oxc AST node.
pub(in super::super) fn expression_effect<'ast>(
    root_kind: AstKind<'ast>,
    len: Offset,
    pure_cache: &mut FxHashMap<Address, OxcExpressionEffect>,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> OxcExpressionEffect {
    match classify_effect(root_kind) {
        EffectClass::TerminalPure => return OxcExpressionEffect::Pure,
        EffectClass::TerminalObservable => return OxcExpressionEffect::Observable,
        EffectClass::Composite => {}
    }
    if let Some(&cached) = pure_cache.get(&root_kind.address()) {
        return cached;
    }
    let initial_scratch = scratch.len();
    let mut stack = Vec::with_capacity(16);
    stack.push(EffectTask::Kind(root_kind));
    let mut outcome = EffectStep::Continue;
    while let Some(task) = stack.pop() {
        match task {
            EffectTask::FinishComposite(addr) => {
                pure_cache.extend([(addr, OxcExpressionEffect::Pure)]);
            }
            EffectTask::Decorators(decs) => {
                if let Some((first, rest)) = decs.split_first() {
                    if !rest.is_empty() {
                        stack.push(EffectTask::Decorators(rest));
                    }
                    stack.push(EffectTask::Kind(AstKind::Decorator(first)));
                }
            }
            EffectTask::ClassElements(elems) => {
                if let Some((first, rest)) = elems.split_first() {
                    if !rest.is_empty() {
                        stack.push(EffectTask::ClassElements(rest));
                    }
                    push_class_element_effect(first, &mut stack);
                }
            }
            EffectTask::ScratchRange { start, cursor, end } => {
                if cursor < end {
                    if let Some(&child) = scratch.get(cursor) {
                        stack.push(EffectTask::ScratchRange {
                            start,
                            cursor: cursor + 1,
                            end,
                        });
                        stack.push(EffectTask::Node(child));
                    } else {
                        scratch.truncate(start);
                    }
                } else {
                    scratch.truncate(start);
                }
            }
            EffectTask::Node(node) => {
                if let OxcKind::Native(native) = node.kind {
                    stack.push(EffectTask::Kind(native));
                } else {
                    let start = scratch.len();
                    children::push_children(node, len, scratch);
                    let end = scratch.len();
                    if start < end {
                        stack.push(EffectTask::ScratchRange {
                            start,
                            cursor: start,
                            end,
                        });
                    }
                }
            }
            EffectTask::Kind(kind) => {
                if step_effect_kind(kind, len, pure_cache, scratch, &mut stack)
                    == EffectStep::Observable
                {
                    outcome = EffectStep::Observable;
                    break;
                }
            }
        }
    }
    if outcome == EffectStep::Observable {
        scratch.truncate(initial_scratch);
        for task in stack {
            if let EffectTask::FinishComposite(addr) = task {
                pure_cache.extend([(addr, OxcExpressionEffect::Observable)]);
            }
        }
        return OxcExpressionEffect::Observable;
    }
    OxcExpressionEffect::Pure
}

/// Answer `StaticName` and non-exact `Numeric*` facts directly from a live AST node.
pub(in super::super) fn literal_or_name_fact(
    source: SourceText<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
) -> SyntaxValue {
    let raw = SourceText(kind.span().source_text(source.0));
    if property == SyntaxProperty::StaticName {
        return static_name_fact(kind, source, raw);
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    NumberBase::Decimal | NumberBase::Float => 10_i64,
                    NumberBase::Binary => 2_i64,
                    NumberBase::Octal => 8_i64,
                    NumberBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            lit.value
                .to_string()
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()))
        } else {
            SyntaxValue::Absent
        };
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return if property == SyntaxProperty::NumericRadix {
            SyntaxValue::Number(
                match lit.base {
                    BigintBase::Decimal => 10_i64,
                    BigintBase::Binary => 2_i64,
                    BigintBase::Octal => 8_i64,
                    BigintBase::Hex => 16_i64,
                }
                .into(),
            )
        } else if property == SyntaxProperty::NumericValue {
            lit.value
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()))
        } else {
            SyntaxValue::Absent
        };
    }
    SyntaxValue::Absent
}

/// Upper bound on retained UTF-8 scratch capacity for `QualifiedName` materialization.
const QNAME_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Record all specifiers from one ES `ImportDeclaration` referencing shared `module_id`.
fn collect_decl_specifiers(
    module: ModuleSpecId,
    specs: &[ImportDeclarationSpecifier<'_>],
    by_symbol: &mut FxHashMap<SymbolId, ImportTarget>,
) {
    for spec in specs {
        match spec {
            ImportDeclarationSpecifier::ImportSpecifier(item) => {
                if let Some(sym) = item.local.symbol_id.get() {
                    drop(by_symbol.insert(
                        sym,
                        ImportTarget {
                            module,
                            export: ImportExportName::Named(item.imported.name().as_str().into()),
                        },
                    ));
                }
            }
            ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                if let Some(sym) = item.local.symbol_id.get() {
                    drop(by_symbol.insert(
                        sym,
                        ImportTarget {
                            module,
                            export: ImportExportName::Default,
                        },
                    ));
                }
            }
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                if let Some(sym) = item.local.symbol_id.get() {
                    drop(by_symbol.insert(
                        sym,
                        ImportTarget {
                            module,
                            export: ImportExportName::Namespace,
                        },
                    ));
                }
            }
        }
    }
}

/// Collect ES import declarations into an O(K + L) shared-prefix `ImportTable`.
pub(in super::super) fn collect_imports(program: &Program<'_>) -> ImportTable {
    let mut modules: Vec<Box<str>> = Vec::new();
    let mut module_ids: FxHashMap<&str, ModuleSpecId> = FxHashMap::default();
    let mut by_symbol = FxHashMap::default();
    for stmt in &program.body {
        let Statement::ImportDeclaration(decl) = stmt else {
            continue;
        };
        let Some(specs) = decl.specifiers.as_ref() else {
            continue;
        };
        if specs.is_empty() {
            continue;
        }
        let spec_str = decl.source.value.as_str();
        let mod_id = if let Some(&existing) = module_ids.get(spec_str) {
            existing
        } else {
            let Ok(raw_id) = u32::try_from(modules.len()) else {
                continue;
            };
            let id = ModuleSpecId(raw_id);
            modules.push(Box::from(spec_str));
            module_ids.extend([(spec_str, id)]);
            id
        };
        collect_decl_specifiers(mod_id, specs, &mut by_symbol);
    }
    ImportTable { modules, by_symbol }
}

/// Inspect scope-aware `QualifiedName` as `&str` using a bounded scratch buffer when needed.
pub(in super::super) fn with_qualified_name_str<R>(
    kind: AstKind<'_>,
    scoping: &Scoping,
    imports: &ImportTable,
    scratch: &mut String,
    mut inspect: impl FnMut(&str) -> R,
) -> StaticNameBytes<R> {
    let mut parts = Vec::new();
    let root = if let AstKind::IdentifierReference(ident) = kind {
        ident
    } else if let AstKind::StaticMemberExpression(member) = kind {
        parts.push(member.property.name.as_str());
        let mut cur = member.object.without_parentheses();
        loop {
            if let Expression::Identifier(ident) = cur {
                break ident.as_ref();
            }
            if let Expression::StaticMemberExpression(inner) = cur {
                parts.push(inner.property.name.as_str());
                cur = inner.object.without_parentheses();
                continue;
            }
            return StaticNameBytes::Absent;
        }
    } else {
        return StaticNameBytes::Absent;
    };
    let import_entry = root
        .reference_id
        .get()
        .and_then(|ref_id| scoping.get_reference(ref_id).symbol_id())
        .and_then(|sym| imports.by_symbol.get(&sym));

    if parts.is_empty() {
        if let Some(entry) = import_entry {
            if matches!(entry.export, ImportExportName::Namespace)
                && let Some(module) = imports
                    .modules
                    .get(usize::try_from(entry.module.0).unwrap_or(usize::MAX))
            {
                return StaticNameBytes::Found(inspect(module.as_ref()));
            }
        } else {
            return StaticNameBytes::Found(inspect(root.name.as_str()));
        }
    }

    scratch.clear();
    if let Some(entry) = import_entry
        && let Some(module) = imports
            .modules
            .get(usize::try_from(entry.module.0).unwrap_or(usize::MAX))
    {
        scratch.push_str(module.as_ref());
        match &entry.export {
            ImportExportName::Named(exported) => {
                scratch.push('.');
                scratch.push_str(exported.as_ref());
            }
            ImportExportName::Default => scratch.push_str(".default"),
            ImportExportName::Namespace => {}
        }
    } else {
        scratch.push_str(root.name.as_str());
    }
    for part in parts.iter().rev() {
        scratch.push('.');
        scratch.push_str(part);
    }
    let result = inspect(scratch.as_str());
    if scratch.capacity() > QNAME_SCRATCH_RETAIN_BYTES {
        scratch.clear();
        scratch.shrink_to(QNAME_SCRATCH_RETAIN_BYTES);
    }
    StaticNameBytes::Found(result)
}

/// Answer scope-aware `QualifiedName` for identifier references and dotted static member chains.
pub(in super::super) fn qualified_name_fact(
    kind: AstKind<'_>,
    scoping: &Scoping,
    imports: &ImportTable,
    scratch: &mut String,
) -> SyntaxValue {
    match with_qualified_name_str(kind, scoping, imports, scratch, |text| {
        SyntaxValue::Text(text.into())
    }) {
        StaticNameBytes::Found(val) => val,
        StaticNameBytes::Absent => SyntaxValue::Absent,
    }
}

/// Inspect `StaticName` as borrowed UTF-8 bytes without heap allocation on common AST kinds.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    kind: AstKind<'_>,
    source: SourceText<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> StaticNameBytes<R> {
    if let AstKind::IdentifierName(ident) = kind {
        return StaticNameBytes::Found(inspect(ident.name.as_str().as_bytes()));
    }
    if let AstKind::IdentifierReference(ident) = kind {
        return StaticNameBytes::Found(inspect(ident.name.as_str().as_bytes()));
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        return StaticNameBytes::Found(inspect(ident.name.as_str().as_bytes()));
    }
    if let AstKind::LabelIdentifier(ident) = kind {
        return StaticNameBytes::Found(inspect(ident.name.as_str().as_bytes()));
    }
    if let AstKind::StringLiteral(lit) = kind {
        return StaticNameBytes::Found(inspect(lit.value.as_str().as_bytes()));
    }
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, PropertyKey::Identifier(_)) {
            return StaticNameBytes::Absent;
        }
        if let PropertyKey::StaticIdentifier(id) = &prop.key {
            return StaticNameBytes::Found(inspect(id.name.as_str().as_bytes()));
        }
        if let PropertyKey::StringLiteral(lit) = &prop.key {
            return StaticNameBytes::Found(inspect(lit.value.as_str().as_bytes()));
        }
        if let PropertyKey::BigIntLiteral(lit) = &prop.key {
            return StaticNameBytes::Found(inspect(lit.value.as_str().as_bytes()));
        }
        if let PropertyKey::BooleanLiteral(lit) = &prop.key {
            return StaticNameBytes::Found(inspect(
                if lit.value {
                    LITERAL_TRUE
                } else {
                    LITERAL_FALSE
                }
                .as_bytes(),
            ));
        }
        if let PropertyKey::NullLiteral(_) = &prop.key {
            return StaticNameBytes::Found(inspect(LITERAL_NULL.as_bytes()));
        }
        if let PropertyKey::RegExpLiteral(re) = &prop.key {
            return StaticNameBytes::Found(inspect(re.span.source_text(source.0).as_bytes()));
        }
        if let PropertyKey::TemplateLiteral(tpl) = &prop.key
            && tpl.is_no_substitution_template()
        {
            return tpl
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map_or(StaticNameBytes::Absent, |cooked| {
                    StaticNameBytes::Found(inspect(cooked.as_str().as_bytes()))
                });
        }
        if let PropertyKey::NumericLiteral(lit) = &prop.key {
            let digits = lit.value.to_string();
            return StaticNameBytes::Found(inspect(digits.as_bytes()));
        }
        return StaticNameBytes::Absent;
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return StaticNameBytes::Found(inspect(lit.value.as_str().as_bytes()));
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_) | AstKind::NullLiteral(_) | AstKind::RegExpLiteral(_)
    ) {
        return StaticNameBytes::Found(inspect(kind.span().source_text(source.0).as_bytes()));
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
    {
        return tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .map_or(StaticNameBytes::Absent, |val| {
                StaticNameBytes::Found(inspect(val.as_str().as_bytes()))
            });
    }
    if let AstKind::NumericLiteral(lit) = kind {
        let digits = lit.value.to_string();
        return StaticNameBytes::Found(inspect(digits.as_bytes()));
    }
    StaticNameBytes::Absent
}

/// Answer `StaticName` directly from a live `AstKind`.
fn static_name_fact(kind: AstKind<'_>, source: SourceText<'_>, raw: SourceText<'_>) -> SyntaxValue {
    if let AstKind::ObjectProperty(prop) = kind {
        if prop.computed && matches!(prop.key, PropertyKey::Identifier(_)) {
            return SyntaxValue::Absent;
        }
        if let PropertyKey::StaticIdentifier(id) = &prop.key {
            return SyntaxValue::Text(id.name.as_str().into());
        }
        if let PropertyKey::StringLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::NumericLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.to_string().into());
        }
        if let PropertyKey::BigIntLiteral(lit) = &prop.key {
            return SyntaxValue::Text(lit.value.as_str().into());
        }
        if let PropertyKey::BooleanLiteral(lit) = &prop.key {
            return SyntaxValue::Text(
                if lit.value {
                    LITERAL_TRUE
                } else {
                    LITERAL_FALSE
                }
                .into(),
            );
        }
        if let PropertyKey::NullLiteral(_) = &prop.key {
            return SyntaxValue::Text(LITERAL_NULL.into());
        }
        if let PropertyKey::RegExpLiteral(re) = &prop.key {
            return SyntaxValue::Text(re.span.source_text(source.0).into());
        }
        if let PropertyKey::TemplateLiteral(tpl) = &prop.key
            && tpl.is_no_substitution_template()
        {
            return tpl
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map_or(SyntaxValue::Absent, |cooked| {
                    SyntaxValue::Text(cooked.as_str().into())
                });
        }
        return SyntaxValue::Absent;
    }
    if let AstKind::IdentifierName(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::IdentifierReference(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::LabelIdentifier(ident) = kind {
        return SyntaxValue::Text(ident.name.as_str().into());
    }
    if let AstKind::NumericLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.to_string().into());
    }
    if let AstKind::BigIntLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if matches!(
        kind,
        AstKind::BooleanLiteral(_) | AstKind::NullLiteral(_) | AstKind::RegExpLiteral(_)
    ) {
        return SyntaxValue::Text(raw.0.into());
    }
    if let AstKind::StringLiteral(lit) = kind {
        return SyntaxValue::Text(lit.value.as_str().into());
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
    {
        return tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked)
            .map_or(SyntaxValue::Absent, |val| {
                SyntaxValue::Text(val.as_str().into())
            });
    }
    SyntaxValue::Absent
}
