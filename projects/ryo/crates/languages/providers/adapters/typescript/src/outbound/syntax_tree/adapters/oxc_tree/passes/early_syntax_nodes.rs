//! Sound per-file present-node bitmask fused into `early_syntax::collect` for `AbsentNodeMask`.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_ast::ast::{
    ArrowFunctionExpression, Class, ClassType, ExportAllDeclaration, ExportNamedDeclaration,
    Function, FunctionType, ImportDeclaration, ImportDeclarationSpecifier, JSXElementName,
    JSXMemberExpressionObject, ModuleExportName, PropertyKey, TSEnumDeclaration, TSEnumMemberName,
    TSImportEqualsDeclaration, TSModuleReference, WithClause,
};
use ryo_language::KindBits;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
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

/// All `Node` kinds reachable inside unwalked TypeScript type annotations, signatures,
/// type parameters, interface bodies, and ambient parameter lists.
const TS_TYPE_REACHABLE_NODES: &[Node] = &[
    // TypeScript type, signature, type-parameter, and modifier-keyword nodes.
    Node::TSAbstractAccessorProperty,
    Node::TSAbstractKeyword,
    Node::TSAbstractMethodDefinition,
    Node::TSAbstractPropertyDefinition,
    Node::TSAnyKeyword,
    Node::TSArrayType,
    Node::TSAsyncKeyword,
    Node::TSBigIntKeyword,
    Node::TSBooleanKeyword,
    Node::TSCallSignatureDeclaration,
    Node::TSClassImplements,
    Node::TSConditionalType,
    Node::TSConstructorType,
    Node::TSConstructSignatureDeclaration,
    Node::TSDeclareKeyword,
    Node::TSExportKeyword,
    Node::TSFunctionType,
    Node::TSImportType,
    Node::TSIndexedAccessType,
    Node::TSIndexSignature,
    Node::TSInferType,
    Node::TSInterfaceBody,
    Node::TSInterfaceHeritage,
    Node::TSIntersectionType,
    Node::TSIntrinsicKeyword,
    Node::TSLiteralType,
    Node::TSMappedType,
    Node::TSMethodSignature,
    Node::TSNamedTupleMember,
    Node::TSNeverKeyword,
    Node::TSNullKeyword,
    Node::TSNumberKeyword,
    Node::TSObjectKeyword,
    Node::TSOptionalType,
    Node::TSParameterProperty,
    Node::TSPrivateKeyword,
    Node::TSPropertySignature,
    Node::TSProtectedKeyword,
    Node::TSPublicKeyword,
    Node::TSQualifiedName,
    Node::TSReadonlyKeyword,
    Node::TSRestType,
    Node::TSStaticKeyword,
    Node::TSStringKeyword,
    Node::TSSymbolKeyword,
    Node::TSTemplateLiteralType,
    Node::TSThisType,
    Node::TSTupleType,
    Node::TSTypeAnnotation,
    Node::TSTypeLiteral,
    Node::TSTypeOperator,
    Node::TSTypeParameter,
    Node::TSTypeParameterDeclaration,
    Node::TSTypeParameterInstantiation,
    Node::TSTypePredicate,
    Node::TSTypeQuery,
    Node::TSTypeReference,
    Node::TSUndefinedKeyword,
    Node::TSUnionType,
    Node::TSUnknownKeyword,
    Node::TSVoidKeyword,
    // Computed signature keys emit the same type wrappers as ordinary expressions.
    Node::TSAsExpression,
    Node::TSInstantiationExpression,
    Node::TSNonNullExpression,
    Node::TSSatisfiesExpression,
    Node::TSTypeAssertion,
    // Non-TS syntax nodes that can appear inside TS types, signatures, parameters, or computed keys.
    Node::Identifier,
    Node::PrivateIdentifier,
    Node::ThisExpression,
    Node::Literal,
    Node::TemplateLiteral,
    Node::TemplateElement,
    Node::UnaryExpression,
    Node::MemberExpression,
    Node::ObjectExpression,
    Node::Property,
    Node::SpreadElement,
    Node::ObjectPattern,
    Node::ArrayPattern,
    Node::AssignmentPattern,
    Node::RestElement,
    Node::Decorator,
    Node::CallExpression,
    Node::BinaryExpression,
    Node::LogicalExpression,
    Node::ConditionalExpression,
    Node::ArrayExpression,
    Node::NewExpression,
    Node::ChainExpression,
    Node::TaggedTemplateExpression,
    Node::SequenceExpression,
    Node::UpdateExpression,
    Node::AssignmentExpression,
];

/// Build a dense kind mask at compile time.
const fn node_words(mut rem: &[Node]) -> [u64; 4] {
    let mut words = [0_u64; 4];
    while let [head, tail @ ..] = rem {
        let code = syntax_types::kind_bits(Kind::Node(*head)).0;
        let bit = 1_u64 << (code & 63_u16);
        match code >> 6_u16 {
            0_u16 => words[0] |= bit,
            1_u16 => words[1] |= bit,
            2_u16 => words[2] |= bit,
            _ => words[3] |= bit,
        }
        rem = tail;
    }
    words
}

/// Kinds reachable through a type or signature omitted from the early syntax walk.
const TS_TYPE_PRESENT_WORDS: [u64; 4] = node_words(TS_TYPE_REACHABLE_NODES);

/// These productions have no type slots of their own. The early syntax walk visits
/// their nested expressions and statements, so any type owner below them contributes
/// a separate bit. Unknown kinds conservatively retain the full type mask.
const TYPE_FREE_WORDS: [u64; 4] = node_words(&[
    Node::Program,
    Node::BlockStatement,
    Node::EmptyStatement,
    Node::ExpressionStatement,
    Node::DebuggerStatement,
    Node::IfStatement,
    Node::ThrowStatement,
    Node::ReturnStatement,
    Node::Literal,
    Node::Identifier,
    Node::ThisExpression,
    Node::ArrayExpression,
    Node::ObjectExpression,
    Node::Property,
    Node::SpreadElement,
    Node::UnaryExpression,
    Node::BinaryExpression,
    Node::LogicalExpression,
    Node::ConditionalExpression,
    Node::SequenceExpression,
    Node::MemberExpression,
    Node::TemplateLiteral,
    Node::TemplateElement,
]);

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

    /// Include unvisited type subtrees only if the walk saw a potential owner.
    #[inline]
    pub(super) fn mark_unvisited_types(&mut self) {
        if self
            .words
            .iter()
            .zip(TYPE_FREE_WORDS)
            .all(|(seen, free)| seen & !free == 0)
        {
            return;
        }
        self.words[0] |= TS_TYPE_PRESENT_WORDS[0];
        self.words[1] |= TS_TYPE_PRESENT_WORDS[1];
        self.words[2] |= TS_TYPE_PRESENT_WORDS[2];
        self.words[3] |= TS_TYPE_PRESENT_WORDS[3];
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

    /// Mark class header and decorator kinds without walking TypeScript type/implements subtrees.
    #[inline]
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
    }

    /// Mark function header and body wrapper kinds without walking TypeScript type annotations.
    #[inline]
    pub(super) fn mark_function_header(&mut self, func: &Function<'_>) {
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

    /// Mark arrow function header and block body kinds without walking TypeScript type annotations.
    #[inline]
    pub(super) fn mark_arrow_header(&mut self, arrow: &ArrowFunctionExpression<'_>) {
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
