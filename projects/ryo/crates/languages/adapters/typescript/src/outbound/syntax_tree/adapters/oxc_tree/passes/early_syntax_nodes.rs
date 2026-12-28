//! Sound per-file present-node bitmask fused into `early_syntax::collect` for `AbsentNodeMask`.

mod ts_types;

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_ast::ast::{
    ArrowFunctionExpression, BindingPattern, Class, ClassType, ExportAllDeclaration,
    ExportNamedDeclaration, Expression, FormalParameters, Function, FunctionType,
    ImportDeclaration, ImportDeclarationSpecifier, JSXElementName, JSXMemberExpressionObject,
    ModuleExportName, PropertyKey, TSClassImplements, TSEnumDeclaration, TSEnumMemberName,
    TSImportEqualsDeclaration, TSIndexSignature, TSInterfaceDeclaration, TSModuleReference,
    TSSignature, TSType, TSTypeAliasDeclaration, TSTypeAnnotation, TSTypeName,
    TSTypeParameterDeclaration, TSTypeParameterInstantiation, WithClause,
};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, KindBits};
use strum::EnumCount as _;

/// Compile-time guarantee that all TypeScript `Node` kind codes fit inside four 64-bit words.
const TS_NODE_WORDS_FIT: () = assert!(
    Node::COUNT <= 256_usize,
    "TypeScript Node kind codes must fit within 256 bits"
);

/// Compile-time guarantee that `Kind::Node` occupies the dense prefix `0..Node::COUNT`.
const TS_NODE_PREFIX_CHECK: () = {
    assert!(
        syntax_types::kind_bits(Kind::Node(Node::AccessorProperty)).0 == 0_u16,
        "first Node variant must start at kind code 0"
    );
    let mut count_u16 = 0_u16;
    let mut idx = 0_usize;
    while idx < Node::COUNT {
        count_u16 += 1_u16;
        idx += 1_usize;
    }
    assert!(
        syntax_types::kind_bits(Kind::Node(Node::TSVoidKeyword)).0 + 1_u16 == count_u16,
        "last Node variant must end at Node::COUNT - 1"
    );
};

/// Compile-time 256-bit word mask covering every TypeScript `Node` kind code (`0..Node::COUNT`).
const fn all_node_words() -> [u64; 4] {
    let mut words = [0_u64; 4];
    let mut idx = 0_usize;
    while idx < Node::COUNT {
        let word_idx = idx >> 6_u32;
        let bit = 1_u64 << (idx & 63_usize);
        match word_idx {
            0_usize => words[0] |= bit,
            1_usize => words[1] |= bit,
            2_usize => words[2] |= bit,
            _ => words[3] |= bit,
        }
        idx += 1_usize;
    }
    words
}

/// Dense 256-bit mask of all `Node` kind codes (`0..Node::COUNT`).
pub(super) const ALL_NODE_WORDS: [u64; 4] = all_node_words();

/// Iterator yielding every raised `KindBits` from a 256-bit `[u64; 4]` bitset.
struct BitWordsIter {
    /// Remaining 64-bit bitset words.
    words: [u64; 4],
    /// Current word index in `0..4`.
    word_idx: usize,
}

impl Iterator for BitWordsIter {
    type Item = KindBits;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while let Some(word) = self.words.get_mut(self.word_idx) {
            if *word != 0_u64 {
                let bit = usize::try_from(word.trailing_zeros()).ok()?;
                *word &= *word - 1_u64;
                let code = u16::try_from((self.word_idx << 6_u32) | bit).ok()?;
                return Some(KindBits(code));
            }
            self.word_idx += 1_usize;
        }
        None
    }
}

/// Iterative worklist task for marking TypeScript type and signature subtrees without recursion.
pub(super) enum TsMarkTask<'a> {
    /// Mark one `TSType` subtree.
    Type(&'a TSType<'a>),
    /// Mark one `TSSignature` subtree.
    Sig(&'a TSSignature<'a>),
    /// Mark one `FormalParameters` subtree inside a TS signature or ambient function.
    Params(&'a FormalParameters<'a>),
    /// Mark one `BindingPattern` subtree inside a TS signature or ambient function.
    Binding(&'a BindingPattern<'a>),
}

/// Bitset accumulating every `ESTree` `Node` kind present in one parsed Oxc program.
pub(in super::super) struct PresentNodes {
    /// Dense 256-bit presence mask indexed by `KindBits(Kind::Node(node))`.
    words: [u64; 4],
}

impl PresentNodes {
    /// Create an empty present-node bitset.
    #[inline]
    pub(super) const fn empty() -> Self {
        let () = TS_NODE_WORDS_FIT;
        let () = TS_NODE_PREFIX_CHECK;
        Self { words: [0_u64; 4] }
    }

    /// Record one `Node` kind as present in O(1) (single shift + OR).
    #[inline]
    pub(super) fn mark(&mut self, node: Node) {
        let idx = usize::from(u16::from(syntax_types::kind_bits(Kind::Node(node))));
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            *word |= 1_u64 << (idx & 63_usize);
        }
    }

    /// Mark every `Node` kind potentially present when an opaque arbitrary expression appears inside a TS type.
    #[inline]
    pub(super) fn mark_all_nodes(&mut self) {
        self.words = ALL_NODE_WORDS;
    }

    /// Complement `self.words` against `ALL_NODE_WORDS` to produce the exact `AbsentNodeMask` bitset.
    pub(in super::super) fn into_absent_mask(self) -> KindMask {
        let absent = [
            ALL_NODE_WORDS[0] & !self.words[0],
            ALL_NODE_WORDS[1] & !self.words[1],
            ALL_NODE_WORDS[2] & !self.words[2],
            ALL_NODE_WORDS[3] & !self.words[3],
        ];
        KindMask::from_iter(BitWordsIter {
            words: absent,
            word_idx: 0_usize,
        })
    }

    /// Mark a `ModuleExportName` (`Identifier` or `Literal`).
    #[inline]
    fn mark_export_name(&mut self, name: &ModuleExportName<'_>) {
        match name {
            ModuleExportName::IdentifierName(_) | ModuleExportName::IdentifierReference(_) => {
                self.mark(Node::Identifier);
            }
            ModuleExportName::StringLiteral(_) => self.mark(Node::Literal),
        }
    }

    /// Mark a `WithClause` (`ImportAttribute` + key/value).
    pub(super) fn mark_with_clause(&mut self, clause: &WithClause<'_>) {
        if !clause.with_entries.is_empty() {
            self.mark(Node::ImportAttribute);
            self.mark(Node::Literal);
            for attr in &clause.with_entries {
                match &attr.key {
                    oxc_ast::ast::ImportAttributeKey::Identifier(_) => self.mark(Node::Identifier),
                    oxc_ast::ast::ImportAttributeKey::StringLiteral(_) => self.mark(Node::Literal),
                }
            }
        }
    }

    /// Mark all `ESTree` child kinds of an `ImportDeclaration`.
    pub(super) fn mark_import_decl(&mut self, imp: &ImportDeclaration<'_>) {
        self.mark(Node::ImportDeclaration);
        self.mark(Node::Literal);
        if let Some(specs) = &imp.specifiers {
            for spec in specs {
                match spec {
                    ImportDeclarationSpecifier::ImportSpecifier(item) => {
                        self.mark(Node::ImportSpecifier);
                        self.mark_export_name(&item.imported);
                        self.mark(Node::Identifier);
                    }
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => {
                        self.mark(Node::ImportDefaultSpecifier);
                        self.mark(Node::Identifier);
                    }
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => {
                        self.mark(Node::ImportNamespaceSpecifier);
                        self.mark(Node::Identifier);
                    }
                }
            }
        }
        if let Some(clause) = imp.with_clause.as_deref() {
            self.mark_with_clause(clause);
        }
    }

    /// Mark all `ESTree` non-declaration child kinds of an `ExportNamedDeclaration`.
    pub(super) fn mark_export_named(&mut self, exp: &ExportNamedDeclaration<'_>) {
        self.mark(Node::ExportNamedDeclaration);
        if !exp.specifiers.is_empty() {
            self.mark(Node::ExportSpecifier);
            for spec in &exp.specifiers {
                self.mark_export_name(&spec.local);
                self.mark_export_name(&spec.exported);
            }
        }
        if exp.source.is_some() {
            self.mark(Node::Literal);
        }
        if let Some(clause) = exp.with_clause.as_deref() {
            self.mark_with_clause(clause);
        }
    }

    /// Mark all `ESTree` child kinds of an `ExportAllDeclaration`.
    pub(super) fn mark_export_all(&mut self, exp: &ExportAllDeclaration<'_>) {
        self.mark(Node::ExportAllDeclaration);
        self.mark(Node::Literal);
        if let Some(exported) = &exp.exported {
            self.mark_export_name(exported);
        }
        if let Some(clause) = exp.with_clause.as_deref() {
            self.mark_with_clause(clause);
        }
    }

    /// Mark a non-computed `PropertyKey` leaf (`Identifier`, `PrivateIdentifier`, or simple literal).
    #[inline]
    pub(super) fn mark_non_computed_prop_key(&mut self, key: &PropertyKey<'_>) {
        if matches!(key, PropertyKey::StaticIdentifier(_)) {
            self.mark(Node::Identifier);
        } else if matches!(key, PropertyKey::PrivateIdentifier(_)) {
            self.mark(Node::PrivateIdentifier);
        } else if matches!(
            key,
            PropertyKey::StringLiteral(_)
                | PropertyKey::NumericLiteral(_)
                | PropertyKey::BigIntLiteral(_)
                | PropertyKey::BooleanLiteral(_)
                | PropertyKey::NullLiteral(_)
                | PropertyKey::RegExpLiteral(_)
        ) {
            self.mark(Node::Literal);
        } else if let Some(expr) = key.as_expression() {
            self.mark_simple_expr_or_all(expr);
        } else {
            // Exhausted `PropertyKey` variants.
        }
    }

    /// Mark all `ESTree` node kinds in a `JSXElementName`.
    pub(super) fn mark_jsx_name(&mut self, name: &JSXElementName<'_>) {
        match name {
            JSXElementName::Identifier(_) | JSXElementName::IdentifierReference(_) => {
                self.mark(Node::JSXIdentifier);
            }
            JSXElementName::NamespacedName(_) => {
                self.mark(Node::JSXNamespacedName);
                self.mark(Node::JSXIdentifier);
            }
            JSXElementName::MemberExpression(mem) => {
                self.mark(Node::JSXMemberExpression);
                self.mark(Node::JSXIdentifier);
                let mut cur = mem.as_ref();
                loop {
                    match &cur.object {
                        JSXMemberExpressionObject::IdentifierReference(_) => {
                            self.mark(Node::JSXIdentifier);
                            break;
                        }
                        JSXMemberExpressionObject::ThisExpression(_) => {
                            self.mark(Node::ThisExpression);
                            break;
                        }
                        JSXMemberExpressionObject::MemberExpression(inner) => cur = inner.as_ref(),
                    }
                }
            }
            JSXElementName::ThisExpression(_) => self.mark(Node::ThisExpression),
        }
    }

    /// Mark class header, decorators, type parameters, super type arguments, and `implements`.
    pub(super) fn mark_class_header(&mut self, class: &Class<'_>) {
        self.mark(match class.r#type {
            ClassType::ClassDeclaration => Node::ClassDeclaration,
            ClassType::ClassExpression => Node::ClassExpression,
        });
        self.mark(Node::ClassBody);
        if class.id.is_some() {
            self.mark(Node::Identifier);
        }
        if !class.decorators.is_empty() {
            self.mark(Node::Decorator);
        }
        if let Some(params) = class.type_parameters.as_deref() {
            self.mark_type_params(params);
        }
        if let Some(args) = class.super_type_arguments.as_deref() {
            self.mark_type_args(args);
        }
        for imp in &class.implements {
            self.mark_class_implements(imp);
        }
    }

    /// Mark function header, type parameters, `this` param, formal params, return type, and body.
    pub(super) fn mark_function_header(
        &mut self,
        func: &Function<'_>,
        include_binding_patterns: Flag,
    ) {
        self.mark(match func.r#type {
            FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
            FunctionType::FunctionExpression => Node::FunctionExpression,
            FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
            FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
        });
        if func.id.is_some() {
            self.mark(Node::Identifier);
        }
        if let Some(params) = func.type_parameters.as_deref() {
            self.mark_type_params(params);
        }
        if let Some(this_p) = func.this_param.as_deref() {
            self.mark(Node::Identifier);
            if let Some(ty) = this_p.type_annotation.as_deref() {
                self.mark_type_annotation(ty);
            }
        }
        self.mark_formal_params(&func.params, include_binding_patterns);
        if let Some(ret) = func.return_type.as_deref() {
            self.mark_type_annotation(ret);
        }
        if let Some(body) = &func.body {
            self.mark(Node::BlockStatement);
            if !body.directives.is_empty() {
                self.mark(Node::ExpressionStatement);
                self.mark(Node::Literal);
            }
        }
    }

    /// Mark arrow function header, type parameters, formal params, return type, and block body.
    pub(super) fn mark_arrow_header(&mut self, arrow: &ArrowFunctionExpression<'_>) {
        self.mark(Node::ArrowFunctionExpression);
        if let Some(params) = arrow.type_parameters.as_deref() {
            self.mark_type_params(params);
        }
        self.mark_formal_params(&arrow.params, Flag::Lowered);
        if let Some(ret) = arrow.return_type.as_deref() {
            self.mark_type_annotation(ret);
        }
        if arrow.get_expression().is_none() {
            self.mark(Node::BlockStatement);
            if !arrow.body.directives.is_empty() {
                self.mark(Node::ExpressionStatement);
                self.mark(Node::Literal);
            }
        }
    }

    /// Mark a `TSImportEqualsDeclaration` and its `module_reference`.
    pub(super) fn mark_ts_import_equals(&mut self, imp: &TSImportEqualsDeclaration<'_>) {
        self.mark(Node::TSImportEqualsDeclaration);
        self.mark(Node::Identifier);
        match &imp.module_reference {
            TSModuleReference::ExternalModuleReference(_) => {
                self.mark(Node::TSExternalModuleReference);
                self.mark(Node::Literal);
            }
            TSModuleReference::IdentifierReference(_) => self.mark(Node::Identifier),
            TSModuleReference::QualifiedName(_) => {
                self.mark(Node::TSQualifiedName);
                self.mark(Node::Identifier);
            }
        }
    }

    /// Mark structural non-expression kinds of a `TSEnumDeclaration`.
    pub(super) fn mark_ts_enum(&mut self, en: &TSEnumDeclaration<'_>) {
        self.mark(Node::TSEnumDeclaration);
        self.mark(Node::Identifier);
        self.mark(Node::TSEnumBody);
        for member in &en.body.members {
            self.mark(Node::TSEnumMember);
            match &member.id {
                TSEnumMemberName::Identifier(_) => self.mark(Node::Identifier),
                TSEnumMemberName::String(_) | TSEnumMemberName::ComputedString(_) => {
                    self.mark(Node::Literal);
                }
                TSEnumMemberName::ComputedTemplateString(tpl) => {
                    self.mark(Node::TemplateLiteral);
                    if !tpl.quasis.is_empty() {
                        self.mark(Node::TemplateElement);
                    }
                }
            }
        }
    }

    /// Mark a simple identifier/member/literal expression directly, else conservatively mark all nodes.
    pub(super) fn mark_simple_expr_or_all(&mut self, expr: &Expression<'_>) {
        let mut cur = expr.without_parentheses();
        loop {
            if matches!(cur, Expression::Identifier(_)) {
                self.mark(Node::Identifier);
                return;
            } else if matches!(cur, Expression::ThisExpression(_)) {
                self.mark(Node::ThisExpression);
                return;
            } else if matches!(
                cur,
                Expression::StringLiteral(_)
                    | Expression::NumericLiteral(_)
                    | Expression::BooleanLiteral(_)
                    | Expression::NullLiteral(_)
                    | Expression::BigIntLiteral(_)
                    | Expression::RegExpLiteral(_)
            ) {
                self.mark(Node::Literal);
                return;
            } else if let Expression::StaticMemberExpression(mem) = cur {
                self.mark(Node::MemberExpression);
                self.mark(Node::Identifier);
                cur = mem.object.without_parentheses();
            } else {
                self.mark_all_nodes();
                return;
            }
        }
    }

    /// Mark a `TSTypeName` chain iteratively.
    pub(super) fn mark_ts_name(&mut self, mut name: &TSTypeName<'_>) {
        loop {
            match name {
                TSTypeName::IdentifierReference(_) => {
                    self.mark(Node::Identifier);
                    return;
                }
                TSTypeName::ThisExpression(_) => {
                    self.mark(Node::ThisExpression);
                    return;
                }
                TSTypeName::QualifiedName(qname) => {
                    self.mark(Node::TSQualifiedName);
                    self.mark(Node::Identifier);
                    name = &qname.left;
                }
            }
        }
    }

    /// Mark a `TSTypeAnnotation` wrapper and its inner `TSType`.
    pub(super) fn mark_type_annotation(&mut self, ann: &TSTypeAnnotation<'_>) {
        self.mark(Node::TSTypeAnnotation);
        self.mark_ts_type(&ann.type_annotation);
    }

    /// Mark a `TSTypeParameterDeclaration` and all constraints/defaults iteratively.
    pub(super) fn mark_type_params(&mut self, decl: &TSTypeParameterDeclaration<'_>) {
        self.mark(Node::TSTypeParameterDeclaration);
        let mut stack = Vec::new();
        ts_types::TsTypeMarker(self).push_type_params_into(decl, &mut stack);
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark a `TSTypeParameterInstantiation` and all type arguments iteratively.
    pub(super) fn mark_type_args(&mut self, args: &TSTypeParameterInstantiation<'_>) {
        self.mark(Node::TSTypeParameterInstantiation);
        let mut stack = Vec::with_capacity(args.params.len());
        stack.extend(args.params.iter().map(TsMarkTask::Type));
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark a `TSClassImplements` entry iteratively.
    pub(super) fn mark_class_implements(&mut self, imp: &TSClassImplements<'_>) {
        self.mark(Node::TSClassImplements);
        self.mark_ts_name(&imp.expression);
        if let Some(args) = imp.type_arguments.as_deref() {
            self.mark_type_args(args);
        }
    }

    /// Mark a `TSIndexSignature` iteratively.
    pub(super) fn mark_ts_index_sig(&mut self, sig: &TSIndexSignature<'_>) {
        self.mark(Node::TSIndexSignature);
        let mut stack = Vec::new();
        for param in &sig.parameters {
            self.mark(Node::Identifier);
            self.mark(Node::TSTypeAnnotation);
            stack.push(TsMarkTask::Type(&param.type_annotation.type_annotation));
        }
        self.mark(Node::TSTypeAnnotation);
        stack.push(TsMarkTask::Type(&sig.type_annotation.type_annotation));
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark a `TSTypeAliasDeclaration` iteratively.
    pub(super) fn mark_ts_type_alias(&mut self, alias: &TSTypeAliasDeclaration<'_>) {
        self.mark(Node::TSTypeAliasDeclaration);
        self.mark(Node::Identifier);
        let mut stack = Vec::new();
        if let Some(params) = alias.type_parameters.as_deref() {
            ts_types::TsTypeMarker(self).push_type_params_into(params, &mut stack);
        }
        stack.push(TsMarkTask::Type(&alias.type_annotation));
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark a `TSInterfaceDeclaration` iteratively.
    pub(super) fn mark_ts_interface(&mut self, iface: &TSInterfaceDeclaration<'_>) {
        self.mark(Node::TSInterfaceDeclaration);
        self.mark(Node::Identifier);
        self.mark(Node::TSInterfaceBody);
        let mut stack = Vec::new();
        if let Some(params) = iface.type_parameters.as_deref() {
            ts_types::TsTypeMarker(self).push_type_params_into(params, &mut stack);
        }
        for ext in &iface.extends {
            self.mark(Node::TSInterfaceHeritage);
            self.mark_simple_expr_or_all(&ext.expression);
            if let Some(args) = ext.type_arguments.as_deref() {
                self.mark(Node::TSTypeParameterInstantiation);
                stack.extend(args.params.iter().map(TsMarkTask::Type));
            }
        }
        stack.extend(iface.body.body.iter().map(TsMarkTask::Sig));
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark formal parameter wrappers, types, decorators, and (for signatures) binding patterns.
    pub(super) fn mark_formal_params(
        &mut self,
        params: &FormalParameters<'_>,
        include_binding_patterns: Flag,
    ) {
        let mut stack = Vec::new();
        for param in &params.items {
            if param.accessibility.is_some() || param.readonly || param.r#override {
                self.mark(Node::TSParameterProperty);
            }
            if param.initializer.is_some() {
                self.mark(Node::AssignmentPattern);
            }
            if !param.decorators.is_empty() {
                self.mark(Node::Decorator);
            }
            if let Some(ty) = param.type_annotation.as_deref() {
                self.mark(Node::TSTypeAnnotation);
                stack.push(TsMarkTask::Type(&ty.type_annotation));
            }
            if include_binding_patterns == Flag::Raised {
                stack.push(TsMarkTask::Binding(&param.pattern));
            }
        }
        if let Some(rest) = &params.rest {
            self.mark(Node::RestElement);
            if !rest.decorators.is_empty() {
                self.mark(Node::Decorator);
            }
            if let Some(ty) = rest.type_annotation.as_deref() {
                self.mark(Node::TSTypeAnnotation);
                stack.push(TsMarkTask::Type(&ty.type_annotation));
            }
            if include_binding_patterns == Flag::Raised {
                stack.push(TsMarkTask::Binding(&rest.rest.argument));
            }
        }
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }

    /// Mark one `TSType` subtree iteratively.
    pub(super) fn mark_ts_type(&mut self, ty: &TSType<'_>) {
        let mut stack = vec![TsMarkTask::Type(ty)];
        ts_types::TsTypeMarker(self).drain_ts_stack(&mut stack);
    }
}
