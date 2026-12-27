//! Pure Rust wire-shape conversions between `ra_ap_syntax` and the domain vocabulary.

use super::types::GreenView;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, LexemeText, Repaired};
use crate::domain::tokens::types::Token;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use ryo_language::author::types::ValidatedSource;
use ryo_language::{ByteSpan, Count, Flag, Offset};

/// Borrowed direct child yielded while stepping through a Rowan green node.
#[derive(Clone, Copy)]
pub(super) enum GreenChild<'ast> {
    /// Direct child grammar production.
    Node {
        /// Borrowed child green node view.
        green: GreenView<'ast>,
        /// Exact source byte length of the child node.
        len: Offset,
    },
    /// Direct child lexical token.
    Token {
        /// Raw Rowan syntax kind of the token.
        kind: SyntaxKind,
        /// Exact source byte length of the token.
        len: Offset,
        /// Borrowed token text slice.
        text: LexemeText<'ast>,
    },
}

impl GreenChild<'_> {
    /// Exact source byte length of this direct child element.
    #[inline]
    pub(super) const fn len(self) -> Offset {
        match self {
            Self::Node { len, .. } | Self::Token { len, .. } => len,
        }
    }
}

/// Return an exact-size forward iterator over direct Rowan green children.
#[inline]
pub(super) fn green_children(
    green: GreenView<'_>,
) -> impl ExactSizeIterator<Item = GreenChild<'_>> + '_ {
    green.0.children().map(|child| match child {
        NodeOrToken::Node(node) => GreenChild::Node {
            green: GreenView(node),
            len: Offset::from(u32::from(node.text_len())),
        },
        NodeOrToken::Token(tok) => GreenChild::Token {
            kind: raw_kind(tok.kind().0),
            len: Offset::from(u32::from(tok.text_len())),
            text: LexemeText(tok.text()),
        },
    })
}

/// Wire-shape wrapper around a `ra_ap_syntax::SyntaxKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct KindSchema(pub SyntaxKind);

/// Wire-shape wrapper for repairing a validated source byte range without shifting offsets.
#[derive(Clone, Copy, Debug)]
pub(super) struct RepairedSourceSchema<'r, 'a> {
    /// Validated source byte runs.
    pub source: &'r ValidatedSource<'a>,
    /// Total source byte length.
    pub length: Count,
}

/// Expands an exhaustive `const fn kind_of(SyntaxKind) -> Kind` without a catch-all arm.
macro_rules! syntax_kind_map {
    (
        tokens { $( $tk_src:ident => $tk_dst:ident, )* }
        nodes { $( $nd_src:ident => $nd_dst:ident, )* }
        extras { $( $ex_src:ident ),* => $ex_dst:ident }
    ) => {
        /// Map a `ra_ap_syntax::SyntaxKind` into Ryo's Rust kind vocabulary.
        #[inline]
        pub(super) const fn kind_of(kind: SyntaxKind) -> Kind {
            match kind {
                $( SyntaxKind::$tk_src => Kind::Token(Token::$tk_dst), )*
                $( SyntaxKind::$nd_src => Kind::Node(Node::$nd_dst), )*
                $( SyntaxKind::$ex_src )|* => Kind::Extra(Extra::$ex_dst),
            }
        }
    };
}

syntax_kind_map! {
    tokens {
        DOLLAR => Dollar,
        SEMICOLON => Semicolon,
        COMMA => Comma,
        L_PAREN => LParen,
        R_PAREN => RParen,
        L_CURLY => LCurly,
        R_CURLY => RCurly,
        L_BRACK => LBrack,
        R_BRACK => RBrack,
        L_ANGLE => LAngle,
        R_ANGLE => RAngle,
        AT => At,
        POUND => Pound,
        TILDE => Tilde,
        QUESTION => Question,
        AMP => Amp,
        PIPE => Pipe,
        PLUS => Plus,
        STAR => Star,
        SLASH => Slash,
        CARET => Caret,
        PERCENT => Percent,
        UNDERSCORE => Underscore,
        DOT => Dot,
        DOT2 => Dot2,
        DOT3 => Dot3,
        DOT2EQ => Dot2eq,
        COLON => Colon,
        COLON2 => Colon2,
        EQ => Eq,
        EQ2 => Eq2,
        FAT_ARROW => FatArrow,
        BANG => Bang,
        NEQ => Neq,
        MINUS => Minus,
        THIN_ARROW => ThinArrow,
        LTEQ => Lteq,
        GTEQ => Gteq,
        PLUSEQ => Pluseq,
        MINUSEQ => Minuseq,
        PIPEEQ => Pipeeq,
        AMPEQ => Ampeq,
        CARETEQ => Careteq,
        SLASHEQ => Slasheq,
        STAREQ => Stareq,
        PERCENTEQ => Percenteq,
        AMP2 => Amp2,
        PIPE2 => Pipe2,
        SHL => Shl,
        SHR => Shr,
        SHLEQ => Shleq,
        SHREQ => Shreq,
        SELF_TYPE_KW => SelfTypeKw,
        ABSTRACT_KW => AbstractKw,
        AS_KW => AsKw,
        BECOME_KW => BecomeKw,
        BOX_KW => BoxKw,
        BREAK_KW => BreakKw,
        CONST_KW => ConstKw,
        CONTINUE_KW => ContinueKw,
        CRATE_KW => CrateKw,
        DO_KW => DoKw,
        ELSE_KW => ElseKw,
        ENUM_KW => EnumKw,
        EXTERN_KW => ExternKw,
        FALSE_KW => FalseKw,
        FINAL_KW => FinalKw,
        FN_KW => FnKw,
        FOR_KW => ForKw,
        IF_KW => IfKw,
        IMPL_KW => ImplKw,
        IN_KW => InKw,
        LET_KW => LetKw,
        LOOP_KW => LoopKw,
        MACRO_KW => MacroKw,
        MATCH_KW => MatchKw,
        MOD_KW => ModKw,
        MOVE_KW => MoveKw,
        MUT_KW => MutKw,
        OVERRIDE_KW => OverrideKw,
        PRIV_KW => PrivKw,
        PUB_KW => PubKw,
        REF_KW => RefKw,
        RETURN_KW => ReturnKw,
        SELF_KW => SelfKw,
        STATIC_KW => StaticKw,
        STRUCT_KW => StructKw,
        SUPER_KW => SuperKw,
        TRAIT_KW => TraitKw,
        TRUE_KW => TrueKw,
        TYPE_KW => TypeKw,
        TYPEOF_KW => TypeofKw,
        UNSAFE_KW => UnsafeKw,
        UNSIZED_KW => UnsizedKw,
        USE_KW => UseKw,
        VIRTUAL_KW => VirtualKw,
        WHERE_KW => WhereKw,
        WHILE_KW => WhileKw,
        YIELD_KW => YieldKw,
        ASM_KW => AsmKw,
        ASYNC_KW => AsyncKw,
        ATT_SYNTAX_KW => AttSyntaxKw,
        AUTO_KW => AutoKw,
        AWAIT_KW => AwaitKw,
        BIKESHED_KW => BikeshedKw,
        BUILTIN_KW => BuiltinKw,
        CFG_ATTR_KW => CfgAttrKw,
        CFG_KW => CfgKw,
        CLOBBER_ABI_KW => ClobberAbiKw,
        DEFAULT_KW => DefaultKw,
        DEREF_KW => DerefKw,
        DYN_KW => DynKw,
        FORMAT_ARGS_KW => FormatArgsKw,
        GEN_KW => GenKw,
        GLOBAL_ASM_KW => GlobalAsmKw,
        INCLUDE_BYTES_KW => IncludeBytesKw,
        INLATEOUT_KW => InlateoutKw,
        INOUT_KW => InoutKw,
        IS_KW => IsKw,
        LABEL_KW => LabelKw,
        LATEOUT_KW => LateoutKw,
        MACRO_RULES_KW => MacroRulesKw,
        MAY_UNWIND_KW => MayUnwindKw,
        NAKED_ASM_KW => NakedAsmKw,
        NOMEM_KW => NomemKw,
        NORETURN_KW => NoreturnKw,
        NOSTACK_KW => NostackKw,
        NULL_KW => NullKw,
        OFFSET_OF_KW => OffsetOfKw,
        OPTIONS_KW => OptionsKw,
        OUT_KW => OutKw,
        PATTERN_TYPE_KW => PatternTypeKw,
        PRESERVES_FLAGS_KW => PreservesFlagsKw,
        PURE_KW => PureKw,
        RAW_KW => RawKw,
        READONLY_KW => ReadonlyKw,
        SAFE_KW => SafeKw,
        SYM_KW => SymKw,
        TRY_KW => TryKw,
        UNION_KW => UnionKw,
        YEET_KW => YeetKw,
        BYTE => Byte,
        BYTE_STRING => ByteString,
        CHAR => Char,
        C_STRING => CString,
        FLOAT_NUMBER => FloatNumber,
        INT_NUMBER => IntNumber,
        STRING => String,
        COMMENT => Comment,
        ERROR => Error,
        FRONTMATTER => Frontmatter,
        IDENT => Ident,
        LIFETIME_IDENT => LifetimeIdent,
        NEWLINE => Newline,
        SHEBANG => Shebang,
        WHITESPACE => Whitespace,
    }
    nodes {
        ABI => Abi,
        ARG_LIST => ArgList,
        ARRAY_EXPR => ArrayExpr,
        ARRAY_TYPE => ArrayType,
        ASM_CLOBBER_ABI => AsmClobberAbi,
        ASM_CONST => AsmConst,
        ASM_DIR_SPEC => AsmDirSpec,
        ASM_EXPR => AsmExpr,
        ASM_LABEL => AsmLabel,
        ASM_OPERAND_EXPR => AsmOperandExpr,
        ASM_OPERAND_NAMED => AsmOperandNamed,
        ASM_OPTION => AsmOption,
        ASM_OPTIONS => AsmOptions,
        ASM_REG_OPERAND => AsmRegOperand,
        ASM_REG_SPEC => AsmRegSpec,
        ASM_SYM => AsmSym,
        ASSOC_ITEM_LIST => AssocItemList,
        ASSOC_TYPE_ARG => AssocTypeArg,
        ATTR => Attr,
        AWAIT_EXPR => AwaitExpr,
        BECOME_EXPR => BecomeExpr,
        BIN_EXPR => BinExpr,
        BLOCK_EXPR => BlockExpr,
        BOX_PAT => BoxPat,
        BREAK_EXPR => BreakExpr,
        CALL_EXPR => CallExpr,
        CAST_EXPR => CastExpr,
        CFG_ATOM => CfgAtom,
        CFG_ATTR_META => CfgAttrMeta,
        CFG_COMPOSITE => CfgComposite,
        CFG_META => CfgMeta,
        CLOSURE_EXPR => ClosureExpr,
        CONST => Const,
        CONST_ARG => ConstArg,
        CONST_BLOCK_PAT => ConstBlockPat,
        CONST_PARAM => ConstParam,
        CONTINUE_EXPR => ContinueExpr,
        DEREF_PAT => DerefPat,
        DYN_TRAIT_TYPE => DynTraitType,
        ENUM => Enum,
        EXPR_STMT => ExprStmt,
        EXTERN_BLOCK => ExternBlock,
        EXTERN_CRATE => ExternCrate,
        EXTERN_ITEM_LIST => ExternItemList,
        FIELD_EXPR => FieldExpr,
        FN => Fn,
        FN_PTR_TYPE => FnPtrType,
        FORMAT_ARGS_ARG => FormatArgsArg,
        FORMAT_ARGS_EXPR => FormatArgsExpr,
        FOR_BINDER => ForBinder,
        FOR_EXPR => ForExpr,
        FOR_TYPE => ForType,
        GENERIC_ARG_LIST => GenericArgList,
        GENERIC_PARAM_LIST => GenericParamList,
        IDENT_PAT => IdentPat,
        IF_EXPR => IfExpr,
        IMPL => Impl,
        IMPL_RESTRICTION => ImplRestriction,
        IMPL_TRAIT_TYPE => ImplTraitType,
        INCLUDE_BYTES_EXPR => IncludeBytesExpr,
        INDEX_EXPR => IndexExpr,
        INFER_TYPE => InferType,
        ITEM_LIST => ItemList,
        KEY_VALUE_META => KeyValueMeta,
        LABEL => Label,
        LET_ELSE => LetElse,
        LET_EXPR => LetExpr,
        LET_STMT => LetStmt,
        LIFETIME => Lifetime,
        LIFETIME_ARG => LifetimeArg,
        LIFETIME_PARAM => LifetimeParam,
        LITERAL => Literal,
        LITERAL_PAT => LiteralPat,
        LOOP_EXPR => LoopExpr,
        MACRO_CALL => MacroCall,
        MACRO_DEF => MacroDef,
        MACRO_EXPR => MacroExpr,
        MACRO_ITEMS => MacroItems,
        MACRO_PAT => MacroPat,
        MACRO_RULES => MacroRules,
        MACRO_STMTS => MacroStmts,
        MACRO_TYPE => MacroType,
        MATCH_ARM => MatchArm,
        MATCH_ARM_LIST => MatchArmList,
        MATCH_EXPR => MatchExpr,
        MATCH_GUARD => MatchGuard,
        METHOD_CALL_EXPR => MethodCallExpr,
        MODULE => Module,
        MUT_RESTRICTION => MutRestriction,
        NAME => Name,
        NAME_REF => NameRef,
        NEVER_TYPE => NeverType,
        NOT_NULL => NotNull,
        OFFSET_OF_EXPR => OffsetOfExpr,
        OR_PAT => OrPat,
        PARAM => Param,
        PARAM_LIST => ParamList,
        PARENTHESIZED_ARG_LIST => ParenthesizedArgList,
        PAREN_EXPR => ParenExpr,
        PAREN_PAT => ParenPat,
        PAREN_TYPE => ParenType,
        PATH => Path,
        PATH_EXPR => PathExpr,
        PATH_META => PathMeta,
        PATH_PAT => PathPat,
        PATH_SEGMENT => PathSegment,
        PATH_TYPE => PathType,
        PATTERN_TYPE => PatternType,
        PREFIX_EXPR => PrefixExpr,
        PTR_TYPE => PtrType,
        RANGE_EXPR => RangeExpr,
        RANGE_PAT => RangePat,
        RECORD_EXPR => RecordExpr,
        RECORD_EXPR_FIELD => RecordExprField,
        RECORD_EXPR_FIELD_LIST => RecordExprFieldList,
        RECORD_FIELD => RecordField,
        RECORD_FIELD_LIST => RecordFieldList,
        RECORD_PAT => RecordPat,
        RECORD_PAT_FIELD => RecordPatField,
        RECORD_PAT_FIELD_LIST => RecordPatFieldList,
        REF_EXPR => RefExpr,
        REF_PAT => RefPat,
        REF_TYPE => RefType,
        RENAME => Rename,
        REST_PAT => RestPat,
        RETURN_EXPR => ReturnExpr,
        RETURN_TYPE_SYNTAX => ReturnTypeSyntax,
        RET_TYPE => RetType,
        SELF_PARAM => SelfParam,
        SLICE_PAT => SlicePat,
        SLICE_TYPE => SliceType,
        SOURCE_FILE => SourceFile,
        STATIC => Static,
        STMT_LIST => StmtList,
        STRUCT => Struct,
        TOKEN_TREE => TokenTree,
        TOKEN_TREE_META => TokenTreeMeta,
        TRAIT => Trait,
        TRY_BLOCK_MODIFIER => TryBlockModifier,
        TRY_EXPR => TryExpr,
        TUPLE_EXPR => TupleExpr,
        TUPLE_FIELD => TupleField,
        TUPLE_FIELD_LIST => TupleFieldList,
        TUPLE_PAT => TuplePat,
        TUPLE_STRUCT_PAT => TupleStructPat,
        TUPLE_TYPE => TupleType,
        TYPE_ALIAS => TypeAlias,
        TYPE_ANCHOR => TypeAnchor,
        TYPE_ARG => TypeArg,
        TYPE_BOUND => TypeBound,
        TYPE_BOUND_LIST => TypeBoundList,
        TYPE_PARAM => TypeParam,
        UNDERSCORE_EXPR => UnderscoreExpr,
        UNION => Union,
        UNSAFE_META => UnsafeMeta,
        USE => Use,
        USE_BOUND_GENERIC_ARGS => UseBoundGenericArgs,
        USE_TREE => UseTree,
        USE_TREE_LIST => UseTreeList,
        VARIANT => Variant,
        VARIANT_LIST => VariantList,
        VISIBILITY => Visibility,
        VISIBILITY_INNER => VisibilityInner,
        WHERE_CLAUSE => WhereClause,
        WHERE_PRED => WherePred,
        WHILE_EXPR => WhileExpr,
        WILDCARD_PAT => WildcardPat,
        YEET_EXPR => YeetExpr,
        YIELD_EXPR => YieldExpr,
    }
    extras { TOMBSTONE, EOF, __LAST => Other }
}

impl From<KindSchema> for Kind {
    #[inline]
    fn from(schema: KindSchema) -> Self {
        kind_of(schema.0)
    }
}

impl<'a> From<RepairedSourceSchema<'_, 'a>> for Repaired<'a> {
    fn from(schema: RepairedSourceSchema<'_, 'a>) -> Self {
        (
            schema.source,
            ByteSpan {
                start: Offset::from(0),
                end: Offset::from(u32::try_from(usize::from(schema.length)).unwrap_or(u32::MAX)),
            },
        )
            .into()
    }
}

/// Repair invalid UTF-8 bytes without shifting byte offsets.
pub(super) fn repaired<'a>(source: &ValidatedSource<'a>, length: Count) -> Repaired<'a> {
    Repaired::from(RepairedSourceSchema { source, length })
}

/// Check whether `root` contains any syntax error node or error token.
pub(super) fn has_syntax_error(root: GreenView<'_>) -> Flag {
    if raw_kind(root.0.kind().0) == SyntaxKind::ERROR {
        return Flag::Raised;
    }
    let mut stack = vec![green_children(root)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        match child {
            GreenChild::Node { green, .. } => {
                if raw_kind(green.0.kind().0) == SyntaxKind::ERROR {
                    return Flag::Raised;
                }
                stack.push(green_children(green));
            }
            GreenChild::Token {
                kind: SyntaxKind::ERROR,
                ..
            } => return Flag::Raised,
            GreenChild::Token { .. } => {}
        }
    }
    Flag::Lowered
}

/// Identifier or keyword token extracted directly from a `NAME_REF` green node.
#[derive(Clone, Copy)]
pub(super) enum NameRefToken<'a> {
    /// No identifier or keyword token found inside the `NAME_REF` node.
    Absent,
    /// Matched identifier or keyword token with its relative byte offset and length.
    Found {
        /// Token text slice borrowed from the green tree.
        text: &'a str,
        /// `ra_ap_syntax::SyntaxKind` of the matched token.
        kind: SyntaxKind,
        /// Byte offset from the start of the `NAME_REF` node.
        offset: u32,
        /// Byte length of the matched token.
        len: u32,
    },
}

/// Extract the direct identifier or path-keyword token inside one `NAME_REF` green node.
pub(super) fn name_ref_token(node: GreenView<'_>) -> NameRefToken<'_> {
    let mut offset = 0_u32;
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Token(tok) = child {
            let kind = raw_kind(tok.kind().0);
            if matches!(
                kind,
                SyntaxKind::IDENT
                    | SyntaxKind::SELF_KW
                    | SyntaxKind::SELF_TYPE_KW
                    | SyntaxKind::SUPER_KW
                    | SyntaxKind::CRATE_KW
            ) {
                return NameRefToken::Found {
                    text: tok.text(),
                    kind,
                    offset,
                    len,
                };
            }
        }
        offset = offset.saturating_add(len);
    }
    NameRefToken::Absent
}

/// Convert a raw Rowan `SyntaxKind` tag back into `ra_ap_syntax::SyntaxKind`.
#[inline]
pub(super) fn raw_kind(raw: impl Into<u16>) -> SyntaxKind {
    SyntaxKind::from(raw.into())
}

/// Whether a `ra_ap_syntax::SyntaxKind` is guaranteed to have zero child grammar productions.
#[inline]
pub(super) const fn is_leaf_kind(raw: SyntaxKind) -> Flag {
    if matches!(
        raw,
        SyntaxKind::NAME
            | SyntaxKind::NAME_REF
            | SyntaxKind::LITERAL
            | SyntaxKind::LIFETIME
            | SyntaxKind::WILDCARD_PAT
            | SyntaxKind::REST_PAT
            | SyntaxKind::UNDERSCORE_EXPR
            | SyntaxKind::ABI
            | SyntaxKind::LIFETIME_ARG
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether a parent `SyntaxKind` can carry an operator token among its direct children.
#[inline]
pub(super) const fn is_operator_parent(raw: SyntaxKind) -> Flag {
    if matches!(
        raw,
        SyntaxKind::BIN_EXPR
            | SyntaxKind::PREFIX_EXPR
            | SyntaxKind::RANGE_EXPR
            | SyntaxKind::RANGE_PAT
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether a parent `SyntaxKind` requires contextual sibling position/separator classification.
#[inline]
pub(super) const fn is_contextual_parent(raw: SyntaxKind) -> Flag {
    if matches!(
        raw,
        SyntaxKind::IF_EXPR
            | SyntaxKind::IMPL
            | SyntaxKind::RANGE_EXPR
            | SyntaxKind::RANGE_PAT
            | SyntaxKind::WHILE_EXPR
            | SyntaxKind::FOR_EXPR
            | SyntaxKind::STMT_LIST
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
