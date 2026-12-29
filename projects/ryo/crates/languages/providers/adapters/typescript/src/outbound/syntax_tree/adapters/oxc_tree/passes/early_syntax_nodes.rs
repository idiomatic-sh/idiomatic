//! Sound per-file present-node bitmask fused into `early_syntax::collect` for `AbsentNodeMask`.

use super::super::types::{
    ChildCollector, FieldFilter, InterestFilter, OptionalNode, OxcNode, ParentContext,
};
use super::early_syntax::{EarlySyntaxChecker, VisitTask, has_use_strict};
use super::early_syntax_redecl::{ScopeKind, ScriptStrictness};
use super::early_syntax_redecl_bind::RedeclBinder;
use super::{child_emit, children, ts_type_children};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_ast::AstKind;
use oxc_ast::ast::TSType;
use oxc_ast::ast::{
    ArrowFunctionExpression, Class, ClassType, ExportAllDeclaration, ExportNamedDeclaration,
    Function, FunctionType, ImportDeclaration, ImportDeclarationSpecifier, JSXElementName,
    JSXMemberExpressionObject, ModuleExportName, PropertyKey, TSEnumDeclaration, TSEnumMemberName,
    TSImportEqualsDeclaration, TSModuleDeclaration, TSModuleDeclarationBody, TSModuleReference,
    WithClause,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{Flag, KindBits, Offset};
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
const ALL_NODE_WORDS: [u64; 4] = all_node_words();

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

/// Bitset accumulating every `ESTree` `Node` kind present in one parsed Oxc program.
pub(in super::super) struct PresentNodes<'a> {
    /// Reusable iterative worklist for subtrees omitted by the early-error walk.
    pending: Vec<OxcNode<'a>>,
    /// Source bound used by the provider's child emitter.
    length: Offset,
    /// Dense 256-bit presence mask indexed by `KindBits(Kind::Node(node))`.
    words: [u64; 4],
}

impl<'a> PresentNodes<'a> {
    /// Create an empty present-node bitset.
    #[inline]
    pub(super) const fn empty(length: Offset) -> Self {
        let () = TS_NODE_WORDS_FIT;
        let () = TS_NODE_PREFIX_CHECK;
        Self {
            words: [0_u64; 4],
            length,
            pending: Vec::new(),
        }
    }

    /// Record a syntax subtree skipped by early-error checking using the same
    /// children as the provider's full preorder, including computed signature keys.
    pub(super) fn mark_subtree(&mut self, kind: AstKind<'a>) {
        if let OptionalNode::Present(root) =
            child_emit::make_native(kind, Field::TypeAnnotation, self.length)
        {
            self.pending.push(root);
            self.drain_subtree();
        }
    }

    /// Emit a type operand of a cast, including any transparent wrappers.
    pub(super) fn mark_type(&mut self, ty: &'a TSType<'a>) {
        let mut collector = ChildCollector {
            out: &mut self.pending,
            interest: InterestFilter::All,
            wanted: FieldFilter::All,
            parent_ctx: ParentContext::Normal,
            sib_edges: SiblingEdges::Both,
        };
        ts_type_children::push_ts_type(&mut collector, ty, Field::TypeAnnotation, self.length);
        self.drain_subtree();
    }

    /// Visit each omitted node once without a recursive type walk.
    fn drain_subtree(&mut self) {
        while let Some(node) = self.pending.pop() {
            self.mark(node.node);
            children::push_children(node, self.length, &mut self.pending);
        }
    }

    /// Record one `Node` kind as present in O(1) (single shift + OR).
    #[inline]
    pub(super) fn mark(&mut self, node: Node) {
        let idx = usize::from(u16::from(syntax_types::kind_bits(Kind::Node(node))));
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            *word |= 1_u64 << (idx & 63_usize);
        }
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
        } else {
            self.words = ALL_NODE_WORDS;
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

    /// Mark class header and decorator kinds and visit type parameters and implemented interfaces.
    #[inline]
    pub(super) fn mark_class_header(&mut self, class: &'a Class<'a>) {
        if let Some(item) = class.type_parameters.as_deref() {
            self.mark_subtree(AstKind::TSTypeParameterDeclaration(item));
        }
        if let Some(item) = class.super_type_arguments.as_deref() {
            self.mark_subtree(AstKind::TSTypeParameterInstantiation(item));
        }
        for item in &class.implements {
            self.mark_subtree(AstKind::TSClassImplements(item));
        }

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
    }

    /// Mark function header and body wrapper kinds along with their type annotations.
    #[inline]
    pub(super) fn mark_function_header(&mut self, func: &'a Function<'a>) {
        if let Some(item) = func.type_parameters.as_deref() {
            self.mark_subtree(AstKind::TSTypeParameterDeclaration(item));
        }
        if let Some(item) = func.return_type.as_deref() {
            self.mark_subtree(AstKind::TSTypeAnnotation(item));
        }
        if let Some(item) = func.this_param.as_deref() {
            self.mark_subtree(AstKind::TSThisParameter(item));
        }

        self.mark(match func.r#type {
            FunctionType::FunctionDeclaration => Node::FunctionDeclaration,
            FunctionType::FunctionExpression => Node::FunctionExpression,
            FunctionType::TSDeclareFunction => Node::TSDeclareFunction,
            FunctionType::TSEmptyBodyFunctionExpression => Node::TSEmptyBodyFunctionExpression,
        });
        if func.id.is_some() {
            self.mark(Node::Identifier);
        }
        if let Some(body) = &func.body {
            self.mark(Node::BlockStatement);
            if !body.directives.is_empty() {
                self.mark(Node::ExpressionStatement);
                self.mark(Node::Literal);
            }
        }
    }

    /// Mark arrow function header and block body kinds along with their type annotations.
    #[inline]
    pub(super) fn mark_arrow_header(&mut self, arrow: &'a ArrowFunctionExpression<'a>) {
        if let Some(item) = arrow.type_parameters.as_deref() {
            self.mark_subtree(AstKind::TSTypeParameterDeclaration(item));
        }
        if let Some(item) = arrow.return_type.as_deref() {
            self.mark_subtree(AstKind::TSTypeAnnotation(item));
        }

        self.mark(Node::ArrowFunctionExpression);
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
}

/// Enter a `TsModule` scope for a namespace block or nested dotted namespace declaration.
pub(super) fn visit_ts_module<'a>(
    checker: &mut EarlySyntaxChecker<'a, '_>,
    module_decl: &'a TSModuleDeclaration<'a>,
    strict: ScriptStrictness,
) -> Result<(), WalkError> {
    let Some(body) = &module_decl.body else {
        return Ok(());
    };
    match body {
        TSModuleDeclarationBody::TSModuleBlock(block) => {
            checker.present.mark(Node::TSModuleBlock);
            if !block.directives.is_empty() {
                checker.present.mark(Node::ExpressionStatement);
                checker.present.mark(Node::Literal);
            }
            let inner_strict = if strict == ScriptStrictness::Strict
                || has_use_strict(&block.directives) == Flag::Raised
            {
                ScriptStrictness::Strict
            } else {
                ScriptStrictness::Sloppy
            };
            checker
                .redecl
                .enter_scope(ScopeKind::TsModule, inner_strict)?;
            checker.stack.push(VisitTask::PopScope);
            checker
                .stack
                .push(VisitTask::Stmts(&block.body, inner_strict));
        }
        TSModuleDeclarationBody::TSModuleDeclaration(inner) => {
            checker.mark_ts_module_header(inner);
            checker.redecl.enter_scope(ScopeKind::TsModule, strict)?;
            checker.stack.push(VisitTask::PopScope);
            RedeclBinder(&mut checker.redecl).bind_ts_module(inner, checker.out)?;
            checker.stack.push(VisitTask::TsModule(inner, strict));
        }
    }
    Ok(())
}
