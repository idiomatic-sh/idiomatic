//! Pure Rust grammar mappings, direct Rowan green-tree children, lazy tokens/comments, and facts.

use super::constants::{CONTEXTUAL_CHILDREN, OPERATOR_PARENTS, RAW_PREFIX};
use super::types::{FactMiss, GreenData, NodePosition, NumericForm, RaNode, Signedness};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::fields::types::SiblingContext;
use crate::domain::labels::types::{Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{
    BASES, DECIMAL, F32_SUFFIX, F64_SUFFIX, I32_SUFFIX, INTEGER_SUFFIXES, U32_SUFFIX,
};
use crate::domain::numeric_literals::types::{
    DecimalEnd, DecodedNumber, DigitsEnd, IntegerValue, Notation, NumberValue, Radix,
};
use crate::domain::syntax::types::{self as syntax_types, Kind, LexemeText, Repaired};
use crate::domain::tokens::types::Token;
use ra_ap_syntax::ast::{
    Attr, Expr, LiteralKind, Meta, Pat, RangeItem as _, RangeOp, String as StringToken, TokenTree,
    UnaryOp,
};
use ra_ap_syntax::{
    AstNode as _, AstToken as _, Edition, NodeOrToken, SyntaxElement, SyntaxKind, SyntaxNode,
    TextRange,
};
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, LiteralKey, RawComment, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitor;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeOperator, OperatorTag, SyntaxToken, TokenSignificance,
    WalkDecision,
};
use ryo_language::{ByteSpan, NameText, Offset, SyntaxProperty};
use std::borrow::Cow;

/// Expands an exhaustive `const fn kind_of(SyntaxKind) -> Kind` without a catch-all arm.
macro_rules! syntax_kind_map {
    (
        tokens { $( $tk_src:ident => $tk_dst:ident, )* }
        nodes { $( $nd_src:ident => $nd_dst:ident, )* }
        extras { $( $ex_src:ident ),* => $ex_dst:ident }
    ) => {
        /// Map a `ra_ap_syntax::SyntaxKind` into Ryo's Rust kind vocabulary.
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

/// Convert a raw Rowan `SyntaxKind` tag back into `ra_ap_syntax::SyntaxKind`.
#[inline]
pub(super) fn raw_kind(raw: impl Into<u16>) -> SyntaxKind {
    SyntaxKind::from(raw.into())
}

/// Repair invalid UTF-8 bytes without shifting byte offsets.
pub(super) fn repaired<'a>(source: &ValidatedSource<'a>, length: usize) -> Repaired<'a> {
    Repaired::from((
        source,
        ByteSpan {
            start: Offset::from(0),
            end: Offset::from(u32::try_from(length).unwrap_or(u32::MAX)),
        },
    ))
}

/// Extract the operator token tag for operator-bearing productions in O(k) direct children.
#[inline]
pub(super) fn node_tag(
    fields: &impl FieldsServicePort,
    green: &GreenData,
    raw: SyntaxKind,
    kind: Kind,
) -> OperatorTag {
    if !OPERATOR_PARENTS.contains(&raw) {
        return OperatorTag::Absent;
    }
    for child in green.children() {
        let NodeOrToken::Token(tok) = child else {
            continue;
        };
        let token_kind = kind_of(raw_kind(tok.kind().0));
        if fields.token_role(kind, token_kind) == Field::Op {
            return OperatorTag::Kind(syntax_types::kind_bits(token_kind));
        }
    }
    OperatorTag::Absent
}

/// Append direct child productions of `parent` in grammar order without allocating a shadow tree.
pub(super) fn push_children<'ast>(
    fields: &impl FieldsServicePort,
    parent: RaNode<'ast>,
    bom: u32,
    out: &mut Vec<RaNode<'ast>>,
) {
    push_children_filtered::<false>(fields, parent, bom, ryo_language::FieldCode::NO_FIELD, out);
}

/// Zero-alloc lookup for the unique child matching `wanted` field (`Absent`, `Single`, or `Multiple`).
pub(super) fn single_field_child<'ast>(
    fields: &impl FieldsServicePort,
    parent: RaNode<'ast>,
    bom: u32,
    wanted: ryo_language::FieldCode,
) -> ryo_language::walk::concepts::syntax_tree::schema::FieldChild<RaNode<'ast>> {
    use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
    let raw_parent = raw_kind(parent.green.kind().0);
    let parent_kind = kind_of(raw_parent);
    let (total_nodes, separator_at) = if CONTEXTUAL_CHILDREN.contains(&raw_parent) {
        let mut nodes = 0_u32;
        let mut sep = None;
        for child in parent.green.children() {
            match child {
                NodeOrToken::Node(_) => nodes += 1,
                NodeOrToken::Token(tok) => {
                    let tok_kind = raw_kind(tok.kind().0);
                    if sep.is_none()
                        && matches!(
                            (raw_parent, tok_kind),
                            (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                                | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                                | (
                                    SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                    SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                                )
                        )
                    {
                        sep = Some(nodes);
                    }
                }
            }
        }
        (nodes, sep)
    } else {
        (0, None)
    };
    let mut cursor = match parent.position {
        NodePosition::Root => bom,
        NodePosition::Child => u32::from(parent.start),
    };
    let mut node_index = 0_u32;
    let mut prior = Precedence::Alone;
    let mut trees = Precedence::Alone;
    let mut found: Option<RaNode<'ast>> = None;
    for child in parent.green.children() {
        let child_len = u32::from(child.text_len());
        if let NodeOrToken::Node(green) = child {
            let child_kind = kind_of(raw_kind(green.kind().0));
            let closing = if total_nodes > 0 && node_index + 1 == total_nodes {
                Closing::Last
            } else {
                Closing::NotLast
            };
            let separator = match separator_at {
                None => Following::Unseparated,
                Some(at) if node_index < at => Following::Before,
                Some(_) => Following::After,
            };
            let field = fields.role(
                parent_kind,
                child_kind,
                SiblingContext {
                    prior,
                    trees,
                    closing,
                    separator,
                },
            );
            if field == wanted {
                if found.is_some() {
                    return FieldChild::Multiple;
                }
                found = Some(RaNode {
                    green,
                    start: Offset::from(cursor),
                    field,
                    ordinal: node_index,
                    position: NodePosition::Child,
                });
            }
            node_index += 1;
            if child_kind != Kind::Node(Node::Attr) {
                prior = Precedence::Preceded;
            }
            if child_kind == Kind::Node(Node::TokenTree) {
                trees = Precedence::Preceded;
            }
        }
        cursor = cursor.saturating_add(child_len);
    }
    match found {
        Some(node) => FieldChild::Single(node),
        None => FieldChild::Absent,
    }
}

pub(super) fn push_field_children<'ast>(
    fields: &impl FieldsServicePort,
    parent: RaNode<'ast>,
    bom: u32,
    wanted: ryo_language::FieldCode,
    out: &mut Vec<RaNode<'ast>>,
) {
    push_children_filtered::<true>(fields, parent, bom, wanted, out);
}

fn push_children_filtered<'ast, const FILTERED: bool>(
    fields: &impl FieldsServicePort,
    parent: RaNode<'ast>,
    bom: u32,
    wanted: ryo_language::FieldCode,
    out: &mut Vec<RaNode<'ast>>,
) {
    let raw_parent = raw_kind(parent.green.kind().0);
    let parent_kind = kind_of(raw_parent);
    let (total_nodes, separator_at) = if CONTEXTUAL_CHILDREN.contains(&raw_parent) {
        let mut nodes = 0_u32;
        let mut sep = None;
        for child in parent.green.children() {
            match child {
                NodeOrToken::Node(_) => nodes += 1,
                NodeOrToken::Token(tok) => {
                    let tok_kind = raw_kind(tok.kind().0);
                    if sep.is_none()
                        && matches!(
                            (raw_parent, tok_kind),
                            (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                                | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                                | (
                                    SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                    SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                                )
                        )
                    {
                        sep = Some(nodes);
                    }
                }
            }
        }
        (nodes, sep)
    } else {
        (0, None)
    };

    let mut cursor = match parent.position {
        NodePosition::Root => bom,
        NodePosition::Child => u32::from(parent.start),
    };
    let mut node_index = 0_u32;
    let mut prior = Precedence::Alone;
    let mut trees = Precedence::Alone;

    for child in parent.green.children() {
        let child_len = u32::from(child.text_len());
        if let NodeOrToken::Node(green) = child {
            let child_kind = kind_of(raw_kind(green.kind().0));
            let closing = if total_nodes > 0 && node_index + 1 == total_nodes {
                Closing::Last
            } else {
                Closing::NotLast
            };
            let separator = match separator_at {
                None => Following::Unseparated,
                Some(at) if node_index < at => Following::Before,
                Some(_) => Following::After,
            };
            let field = fields.role(
                parent_kind,
                child_kind,
                SiblingContext {
                    prior,
                    trees,
                    closing,
                    separator,
                },
            );
            if !FILTERED || field == wanted {
                out.push(RaNode {
                    green,
                    start: Offset::from(cursor),
                    field,
                    ordinal: node_index,
                    position: NodePosition::Child,
                });
            }
            node_index += 1;
            if child_kind != Kind::Node(Node::Attr) {
                prior = Precedence::Preceded;
            }
            if child_kind == Kind::Node(Node::TokenTree) {
                trees = Precedence::Preceded;
            }
        }
        cursor = cursor.saturating_add(child_len);
    }
}

/// Zero-copy preorder walk directly over Rowan's `GreenData` children without allocating child buffers.
pub(super) fn walk_green_preorder<'ast, V: PreorderVisitor<RaNode<'ast>>>(
    fields: &impl FieldsServicePort,
    root: RaNode<'ast>,
    bom: u32,
    visitor: &mut V,
) -> Result<(), WalkError> {
    fn visit_node<'ast, V: PreorderVisitor<RaNode<'ast>>>(
        fields: &impl FieldsServicePort,
        node: RaNode<'ast>,
        bom: u32,
        visitor: &mut V,
    ) -> Result<(), WalkError> {
        let raw_parent = raw_kind(node.green.kind().0);
        let parent_kind = kind_of(raw_parent);
        let (total_nodes, separator_at) = if CONTEXTUAL_CHILDREN.contains(&raw_parent) {
            let mut nodes = 0_u32;
            let mut sep = None;
            for child in node.green.children() {
                match child {
                    NodeOrToken::Node(_) => nodes += 1,
                    NodeOrToken::Token(tok) => {
                        let tok_kind = raw_kind(tok.kind().0);
                        if sep.is_none()
                            && matches!(
                                (raw_parent, tok_kind),
                                (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                                    | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                                    | (
                                        SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                        SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                                    )
                            )
                        {
                            sep = Some(nodes);
                        }
                    }
                }
            }
            (nodes, sep)
        } else {
            (0, None)
        };

        let mut cursor = match node.position {
            NodePosition::Root => bom,
            NodePosition::Child => u32::from(node.start),
        };
        let mut node_index = 0_u32;
        let mut prior = Precedence::Alone;
        let mut trees = Precedence::Alone;

        for child in node.green.children() {
            let child_len = u32::from(child.text_len());
            if let NodeOrToken::Node(green) = child {
                let raw_child = raw_kind(green.kind().0);
                let child_kind = kind_of(raw_child);
                let kind_bits = syntax_types::kind_bits(child_kind);
                match visitor.interest(kind_bits) {
                    NodeInterest::SkipSubtree => {}
                    NodeInterest::DescendOnly => {
                        let ra = RaNode {
                            green,
                            start: Offset::from(cursor),
                            field: ryo_language::FieldCode::NO_FIELD,
                            ordinal: node_index,
                            position: NodePosition::Child,
                        };
                        visit_node(fields, ra, bom, visitor)?;
                    }
                    NodeInterest::Visit => {
                        let closing = if total_nodes > 0 && node_index + 1 == total_nodes {
                            Closing::Last
                        } else {
                            Closing::NotLast
                        };
                        let separator = match separator_at {
                            None => Following::Unseparated,
                            Some(at) if node_index < at => Following::Before,
                            Some(_) => Following::After,
                        };
                        let field = fields.role(
                            parent_kind,
                            child_kind,
                            SiblingContext {
                                prior,
                                trees,
                                closing,
                                separator,
                            },
                        );
                        let ra = RaNode {
                            green,
                            start: Offset::from(cursor),
                            field,
                            ordinal: node_index,
                            position: NodePosition::Child,
                        };
                        let facts = NodeFacts {
                            kind: kind_bits,
                            field,
                            tag: node_tag(fields, green, raw_child, child_kind),
                            span: ByteSpan {
                                start: Offset::from(cursor),
                                end: Offset::from(cursor.saturating_add(child_len)),
                            },
                        };
                        if visitor.enter(ra, facts)? == WalkDecision::Descend {
                            visit_node(fields, ra, bom, visitor)?;
                            visitor.leave(ra);
                        }
                    }
                }
                node_index += 1;
                if child_kind != Kind::Node(Node::Attr) {
                    prior = Precedence::Preceded;
                }
                if child_kind == Kind::Node(Node::TokenTree) {
                    trees = Precedence::Preceded;
                }
            }
            cursor = cursor.saturating_add(child_len);
        }
        Ok(())
    }

    let raw_root = raw_kind(root.green.kind().0);
    let root_kind = kind_of(raw_root);
    let kind_bits = syntax_types::kind_bits(root_kind);
    match visitor.interest(kind_bits) {
        NodeInterest::SkipSubtree => Ok(()),
        NodeInterest::DescendOnly => visit_node(fields, root, bom, visitor),
        NodeInterest::Visit => {
            let facts = NodeFacts {
                kind: kind_bits,
                field: root.field,
                tag: node_tag(fields, root.green, raw_root, root_kind),
                span: ByteSpan {
                    start: root.start,
                    end: Offset::from(bom.saturating_add(u32::from(root.green.text_len()))),
                },
            };
            if visitor.enter(root, facts)? == WalkDecision::Descend {
                visit_node(fields, root, bom, visitor)?;
                visitor.leave(root);
            }
            Ok(())
        }
    }
}

/// Extract the direct operator token metadata in O(1) directly from operator-bearing green nodes.
pub(super) fn node_operator(
    fields: &impl FieldsServicePort,
    parent: RaNode<'_>,
    bom: u32,
) -> NodeOperator {
    let parent_kind = kind_of(raw_kind(parent.green.kind().0));
    if !matches!(
        parent_kind,
        Kind::Node(Node::BinExpr | Node::PrefixExpr | Node::RangeExpr | Node::RangePat)
    ) {
        return NodeOperator::Absent;
    }
    let mut cursor = match parent.position {
        NodePosition::Root => bom,
        NodePosition::Child => u32::from(parent.start),
    };
    for child in parent.green.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Token(tok) = child {
            let raw_tok = raw_kind(tok.kind().0);
            if !raw_tok.is_trivia() {
                let tok_kind = kind_of(raw_tok);
                let role = fields.token_role(parent_kind, tok_kind);
                if role == Field::Op {
                    return NodeOperator::Present {
                        kind: syntax_types::kind_bits(tok_kind),
                        field: fields.field_bits(role),
                        span: ByteSpan {
                            start: Offset::from(cursor),
                            end: Offset::from(cursor.saturating_add(len)),
                        },
                    };
                }
            }
        }
        cursor = cursor.saturating_add(len);
    }
    NodeOperator::Absent
}

/// Append direct lexical tokens and trivia owned by `parent` (O(k), zero recursion).
pub(super) fn push_tokens(
    fields: &impl FieldsServicePort,
    parent: RaNode<'_>,
    bom: u32,
    out: &mut Vec<SyntaxToken>,
) {
    let parent_kind = kind_of(raw_kind(parent.green.kind().0));
    let mut cursor = match parent.position {
        NodePosition::Root => bom,
        NodePosition::Child => u32::from(parent.start),
    };

    for child in parent.green.children() {
        let len = u32::from(child.text_len());
        match child {
            NodeOrToken::Node(_) => {}
            NodeOrToken::Token(tok) => {
                let raw_tok = raw_kind(tok.kind().0);
                let tok_kind = kind_of(raw_tok);
                let significance = if raw_tok.is_trivia() {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                };
                let field = if significance == TokenSignificance::Trivia {
                    ryo_language::FieldCode::NO_FIELD
                } else {
                    fields.field_bits(fields.token_role(parent_kind, tok_kind))
                };
                out.push(SyntaxToken {
                    kind: syntax_types::kind_bits(tok_kind),
                    field,
                    span: ByteSpan {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    significance,
                });
            }
        }
        cursor = cursor.saturating_add(len);
    }
}

/// Lazily collect every raw comment in byte order across `root`.
pub(super) fn collect_comments(root: &GreenData, bom: u32) -> Box<[RawComment]> {
    enum Step<'a> {
        Node(&'a GreenData),
        Token(SyntaxKind, &'a str),
    }

    let mut comments = Vec::new();
    let mut stack = vec![Step::Node(root)];
    let mut cursor = bom;

    while let Some(step) = stack.pop() {
        match step {
            Step::Node(green) => {
                let start = stack.len();
                for child in green.children() {
                    match child {
                        NodeOrToken::Node(node) => stack.push(Step::Node(node)),
                        NodeOrToken::Token(tok) => {
                            stack.push(Step::Token(raw_kind(tok.kind().0), tok.text()));
                        }
                    }
                }
                if let Some(added) = stack.get_mut(start..) {
                    added.reverse();
                }
            }
            Step::Token(raw_tok, text) => {
                let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
                let start = cursor;
                cursor = cursor.saturating_add(len);
                if raw_tok == SyntaxKind::COMMENT {
                    let finish = if text.as_bytes().get(1) == Some(&b'*') {
                        if text.ends_with("*/") {
                            cursor.saturating_sub(2)
                        } else {
                            cursor
                        }
                    } else {
                        cursor.saturating_sub(u32::from(text.ends_with('\r')))
                    };
                    comments.push(RawComment {
                        span: ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(cursor),
                        },
                        body: ByteSpan {
                            start: Offset::from(start.saturating_add(2)),
                            end: Offset::from(finish),
                        },
                    });
                }
            }
        }
    }
    comments.into_boxed_slice()
}

/// Resolve one requested Rust language fact directly from a borrowed `GreenData` node.
pub(super) fn node_fact(
    green: &GreenData,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::ExpressionKey => Ok(expression_key(green).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::ExpressionPure => Ok(expression_pure(green).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => {
            Ok(decoration_fact(green, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericValue
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericIntegerGroup
        | SyntaxProperty::NumericFractionGroup
        | SyntaxProperty::NumericIntegerLength
        | SyntaxProperty::NumericFractionLength
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericWidth
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(expression_fact(green, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
    }
}

/// Check whether `green` contains any error node or error token.
fn has_syntax_error(root: &GreenData) -> bool {
    let mut stack = vec![root];
    while let Some(green) = stack.pop() {
        if raw_kind(green.kind().0) == SyntaxKind::ERROR {
            return true;
        }
        for child in green.children() {
            match child {
                NodeOrToken::Node(node) => stack.push(node),
                NodeOrToken::Token(tok) if raw_kind(tok.kind().0) == SyntaxKind::ERROR => {
                    return true;
                }
                NodeOrToken::Token(_) => {}
            }
        }
    }
    false
}

/// Evaluate `ExpressionPure` directly on `GreenData` without constructing a `SyntaxNode`.
fn expression_pure(root: &GreenData) -> Result<SyntaxValue, FactMiss> {
    if !Expr::can_cast(raw_kind(root.kind().0)) || has_syntax_error(root) {
        return Err(FactMiss::Syntax);
    }
    let mut stack = vec![root];
    while let Some(green) = stack.pop() {
        let kind = raw_kind(green.kind().0);
        if matches!(
            kind,
            SyntaxKind::CALL_EXPR
                | SyntaxKind::METHOD_CALL_EXPR
                | SyntaxKind::MACRO_EXPR
                | SyntaxKind::MACRO_CALL
                | SyntaxKind::CLOSURE_EXPR
                | SyntaxKind::TRY_EXPR
                | SyntaxKind::AWAIT_EXPR
                | SyntaxKind::RETURN_EXPR
                | SyntaxKind::BREAK_EXPR
                | SyntaxKind::CONTINUE_EXPR
                | SyntaxKind::BLOCK_EXPR
                | SyntaxKind::IF_EXPR
                | SyntaxKind::MATCH_EXPR
                | SyntaxKind::LOOP_EXPR
                | SyntaxKind::WHILE_EXPR
                | SyntaxKind::FOR_EXPR
                | SyntaxKind::YIELD_EXPR
                | SyntaxKind::YEET_EXPR
                | SyntaxKind::BECOME_EXPR
                | SyntaxKind::LET_EXPR
                | SyntaxKind::FORMAT_ARGS_EXPR
                | SyntaxKind::ASM_EXPR
                | SyntaxKind::UNDERSCORE_EXPR
        ) {
            return Ok(SyntaxValue::Number(0_i64.into()));
        }
        for child in green.children() {
            match child {
                NodeOrToken::Node(node) => stack.push(node),
                NodeOrToken::Token(tok)
                    if kind == SyntaxKind::BIN_EXPR
                        && matches!(
                            raw_kind(tok.kind().0),
                            SyntaxKind::EQ
                                | SyntaxKind::PLUSEQ
                                | SyntaxKind::MINUSEQ
                                | SyntaxKind::STAREQ
                                | SyntaxKind::SLASHEQ
                                | SyntaxKind::PERCENTEQ
                                | SyntaxKind::SHLEQ
                                | SyntaxKind::SHREQ
                                | SyntaxKind::CARETEQ
                                | SyntaxKind::PIPEEQ
                                | SyntaxKind::AMPEQ
                        ) =>
                {
                    return Ok(SyntaxValue::Number(0_i64.into()));
                }
                NodeOrToken::Token(_) => {}
            }
        }
    }
    Ok(SyntaxValue::Number(1_i64.into()))
}

/// Step on the explicit work stack used by `expression_key`.
enum KeyStep<'a> {
    /// Enter a Rowan green node.
    Enter(&'a GreenData),
    /// Leave the active Rowan green node.
    Exit,
    /// Visit one lexical token directly.
    Token(SyntaxKind, &'a str),
}

/// Mutable state carried while building an `ExpressionKey`.
struct KeyState {
    /// Serialized structural key.
    key: String,
    /// Collected numeric literals in visit order.
    literals: Vec<LiteralKey>,
    /// Nesting depth inside macro `TOKEN_TREE`s.
    macro_depth: u32,
    /// Active ancestor expression frames `(kind, first_literal, other_operands)`.
    frames: Vec<(SyntaxKind, usize, usize)>,
    /// Literal index pending `as i32`/`u32` cast normalization.
    cast_operand: Option<usize>,
    /// Count of non-literal/non-arithmetic operands seen so far.
    other_operands: usize,
}

/// Serialize `ExpressionKey` directly from `GreenData` without re-lexing or re-parsing.
fn expression_key(root: &GreenData) -> Result<SyntaxValue, FactMiss> {
    if !Expr::can_cast(raw_kind(root.kind().0)) || has_syntax_error(root) {
        return Err(FactMiss::Syntax);
    }

    let mut state = KeyState {
        key: String::with_capacity(usize::from(root.text_len())),
        literals: Vec::new(),
        macro_depth: 0,
        frames: Vec::new(),
        cast_operand: None,
        other_operands: 0,
    };
    let mut work = vec![KeyStep::Enter(root)];

    while let Some(step) = work.pop() {
        match step {
            KeyStep::Enter(green) => {
                let kind = raw_kind(green.kind().0);
                state.macro_depth += u32::from(kind == SyntaxKind::TOKEN_TREE);
                if !matches!(
                    kind,
                    SyntaxKind::LITERAL
                        | SyntaxKind::PAREN_EXPR
                        | SyntaxKind::PREFIX_EXPR
                        | SyntaxKind::BIN_EXPR
                ) {
                    state.other_operands += 1;
                }
                state
                    .frames
                    .push((kind, state.literals.len(), state.other_operands));
                if kind != SyntaxKind::PAREN_EXPR {
                    state.key.push('(');
                }
                work.push(KeyStep::Exit);
                let start = work.len();
                for child in green.children() {
                    match child {
                        NodeOrToken::Node(node) => work.push(KeyStep::Enter(node)),
                        NodeOrToken::Token(tok) => {
                            work.push(KeyStep::Token(raw_kind(tok.kind().0), tok.text()));
                        }
                    }
                }
                if let Some(added) = work.get_mut(start..) {
                    added.reverse();
                }
            }
            KeyStep::Exit => {
                let (kind, first, others) = state.frames.pop().ok_or(FactMiss::Syntax)?;
                if matches!(kind, SyntaxKind::LITERAL | SyntaxKind::BIN_EXPR)
                    && others == state.other_operands
                    && matches!(
                        state
                            .frames
                            .iter()
                            .rev()
                            .map(|frame| frame.0)
                            .find(|ancestor| !matches!(
                                ancestor,
                                SyntaxKind::PAREN_EXPR | SyntaxKind::PREFIX_EXPR
                            )),
                        Some(
                            SyntaxKind::CAST_EXPR
                                | SyntaxKind::ARG_LIST
                                | SyntaxKind::METHOD_CALL_EXPR
                        )
                    )
                    && let Some(numbers) = state.literals.get_mut(first..)
                {
                    resolve_numbers(numbers);
                }
                state.macro_depth -= u32::from(kind == SyntaxKind::TOKEN_TREE);
                if kind != SyntaxKind::PAREN_EXPR {
                    state.key.push(')');
                }
            }
            KeyStep::Token(kind, text) => emit_key_token(kind, text, &mut state)?,
        }
    }
    if !state.frames.is_empty() {
        return Err(FactMiss::Syntax);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: state.key.into_boxed_str(),
        literals: state.literals.into_boxed_slice(),
    }))
}

/// Append one token to `state` and update numeric literal / cast state.
fn emit_key_token(kind: SyntaxKind, text: &str, state: &mut KeyState) -> Result<(), FactMiss> {
    if kind.is_trivia()
        || (matches!(kind, SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
            && state
                .frames
                .last()
                .is_some_and(|frame| frame.0 == SyntaxKind::PAREN_EXPR))
    {
        return Ok(());
    }
    if matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER) && state.macro_depth == 0 {
        state
            .literals
            .push(numeric_key(LexemeText(text), &mut state.key)?);
    } else {
        if let Some(first) = state.cast_operand.take()
            && kind == SyntaxKind::IDENT
            && matches!(text, I32_SUFFIX | U32_SUFFIX)
            && let Some([LiteralKey::Integer(name)]) = state.literals.get_mut(first..)
            && name.as_ref() == U32_SUFFIX
        {
            *name = Box::from(I32_SUFFIX);
        }
        if kind == SyntaxKind::AS_KW
            && let Some(&(SyntaxKind::CAST_EXPR, first, others)) = state.frames.last()
            && others == state.other_operands
        {
            state.cast_operand = Some(first);
        }
        state.key.push_str(text);
    }
    state.key.push('\0');
    Ok(())
}

/// Resolve numeric literal precisions inside a closed operand.
fn resolve_numbers(numbers: &mut [LiteralKey]) {
    let single = numbers
        .iter()
        .any(|number| matches!(number, LiteralKey::Single(_)));
    let integer = numbers
        .iter()
        .find_map(|number| match number {
            LiteralKey::Integer(name) => (!name.is_empty()).then_some(name.as_ref()),
            LiteralKey::Single(_) | LiteralKey::Double(_) | LiteralKey::Inferred(..) => None,
        })
        .map(Box::<str>::from);
    for number in numbers {
        match number {
            LiteralKey::Inferred(wide, narrow) => {
                *number = if single {
                    LiteralKey::Single(*narrow)
                } else {
                    LiteralKey::Double(*wide)
                };
            }
            LiteralKey::Integer(name) if name.is_empty() => {
                *name = Box::from(integer.as_deref().unwrap_or(I32_SUFFIX));
            }
            LiteralKey::Integer(_) | LiteralKey::Single(_) | LiteralKey::Double(_) => {}
        }
    }
}

/// Decode one numeric literal token into its expression-key representation.
fn numeric_key(text: LexemeText<'_>, key: &mut String) -> Result<LiteralKey, FactMiss> {
    let number = decode_number(text)?;
    let suffix = number.suffix.map(<&str>::from);
    match number.value {
        NumberValue::Integer(value) => {
            key.push_str(&value.0.to_string());
            Ok(LiteralKey::Integer(
                suffix.map_or_else(Box::default, Box::from),
            ))
        }
        NumberValue::Float(bits) => {
            key.push('#');
            match suffix {
                Some(F32_SUFFIX) => Ok(LiteralKey::Single(bits.into())),
                Some(F64_SUFFIX) => Ok(LiteralKey::Double(bits.into())),
                None => Ok(LiteralKey::Inferred(
                    bits.into(),
                    parse_float(text, LexemeText(F32_SUFFIX))?.into(),
                )),
                Some(_) => Err(FactMiss::Syntax),
            }
        }
    }
}

/// Decode one Rust integer or floating-point literal.
fn decode_number(written: LexemeText<'_>) -> Result<DecodedNumber<'_>, FactMiss> {
    let text = written.0;
    let (suffix, value) = if let Some((rest, radix)) = BASES
        .iter()
        .find_map(|(prefix, radix)| Some((text.strip_prefix(prefix)?, Radix(*radix))))
    {
        let end_idx = rest
            .char_indices()
            .find(|(_, ch)| *ch != '_' && !ch.is_digit(radix.0.max(10)))
            .map_or(rest.len(), |(at, _)| at);
        let (digits, suffix) = rest.split_at(end_idx);
        if !suffix.is_empty() && !INTEGER_SUFFIXES.contains(&suffix) {
            return Err(FactMiss::Syntax);
        }
        (
            suffix,
            NumberValue::Integer(parse_integer(LexemeText(digits), radix)?),
        )
    } else {
        let decimal = decimal_end(written);
        let (digits, suffix) = text.split_at(decimal.end.0);
        let value = if decimal.notation == Notation::Integer
            && (suffix.is_empty() || INTEGER_SUFFIXES.contains(&suffix))
        {
            NumberValue::Integer(parse_integer(LexemeText(digits), DECIMAL)?)
        } else {
            NumberValue::Float(parse_float(LexemeText(digits), LexemeText(suffix))?)
        };
        (suffix, value)
    };
    Ok(DecodedNumber {
        value,
        suffix: (!suffix.is_empty()).then_some(NameText::from(suffix)),
    })
}

/// Decode integer digits in `radix`, ignoring `_`.
fn parse_integer(digits: LexemeText<'_>, radix: Radix) -> Result<IntegerValue, FactMiss> {
    let mut value: u128 = 0;
    let mut counted = false;
    for ch in digits.0.chars().filter(|ch| *ch != '_') {
        let digit = ch.to_digit(radix.0).ok_or(FactMiss::Syntax)?;
        value = value
            .checked_mul(u128::from(radix.0))
            .ok_or(FactMiss::Overflow)?
            .checked_add(u128::from(digit))
            .ok_or(FactMiss::Overflow)?;
        counted = true;
    }
    counted
        .then_some(IntegerValue(value))
        .ok_or(FactMiss::Syntax)
}

/// Decode floating-point digits with optional `f32`/`f64` suffix into IEEE-754 bits.
fn parse_float(digits: LexemeText<'_>, suffix: LexemeText<'_>) -> Result<FloatBits, FactMiss> {
    let text: Cow<'_, str> = if digits.0.contains('_') {
        Cow::Owned(digits.0.chars().filter(|ch| *ch != '_').collect())
    } else {
        Cow::Borrowed(digits.0)
    };
    if suffix.0 == F32_SUFFIX {
        text.parse::<f32>()
            .map(|value| FloatBits::from(f64::from(value).to_bits()))
            .map_err(|_error| FactMiss::Syntax)
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        text.parse::<f64>()
            .map(|value| FloatBits::from(value.to_bits()))
            .map_err(|_error| FactMiss::Syntax)
    } else {
        Err(FactMiss::Syntax)
    }
}

/// Find where the decimal mantissa and optional exponent end.
fn decimal_end(text: LexemeText<'_>) -> DecimalEnd {
    let bytes = text.0.as_bytes();
    let digits_from = |from| {
        from + bytes
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || **byte == b'_')
            .count()
    };
    let mut end_idx = digits_from(0);
    let mut notation = Notation::Integer;
    if bytes.get(end_idx) == Some(&b'.') {
        end_idx = digits_from(end_idx + 1);
        notation = Notation::Float;
    }
    if matches!(bytes.get(end_idx), Some(b'e' | b'E')) {
        let signed = end_idx + 1 + usize::from(matches!(bytes.get(end_idx + 1), Some(b'+' | b'-')));
        let after = digits_from(signed);
        if bytes
            .get(signed..after)
            .is_some_and(|exp| exp.iter().any(u8::is_ascii_digit))
        {
            end_idx = after;
            notation = Notation::Float;
        }
    }
    DecimalEnd {
        end: DigitsEnd(end_idx),
        notation,
    }
}

/// Extract `DecorationTarget`, `DecorationArguments`, or `DecorationItem` without reparsing.
fn decoration_fact(green: &GreenData, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    if raw_kind(green.kind().0) != SyntaxKind::ATTR || has_syntax_error(green) {
        return Err(FactMiss::Inapplicable);
    }
    let root = SyntaxNode::new_root(green.to_owned());
    let attr = Attr::cast(root).ok_or(FactMiss::Syntax)?;
    if property == SyntaxProperty::DecorationTarget {
        attr.path()
            .map(|path| SyntaxValue::Text(path.to_string().into()))
            .ok_or(FactMiss::Inapplicable)
    } else if property == SyntaxProperty::DecorationArguments {
        attr.as_simple_call()
            .map(|(_, args)| SyntaxValue::Text(args.to_string().into()))
            .ok_or(FactMiss::Inapplicable)
    } else if property == SyntaxProperty::DecorationItem {
        let items = decoration_items(&attr)?;
        Ok(SyntaxValue::Items(items.into_boxed_slice()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Attribute payload variant when reading `DecorationItem` entries.
#[derive(Clone, Copy)]
enum AttrPayload<'a> {
    /// Standalone path.
    Path,
    /// Literal value after `=`.
    Literal(&'a SyntaxElement),
}

/// Normalize a path slice from an attribute token tree without trivia or `r#`.
fn attr_path_key(parts: &[SyntaxElement]) -> Result<String, FactMiss> {
    let mut key = String::new();
    let mut rest = parts;
    while let Some((part, tail)) = rest.split_first() {
        if !key.is_empty() || part.kind() == SyntaxKind::COLON {
            let [first, second, more @ ..] = rest else {
                return Err(FactMiss::Syntax);
            };
            if first.kind() != SyntaxKind::COLON
                || second.kind() != SyntaxKind::COLON
                || first.text_range().end() != second.text_range().start()
                || more.is_empty()
            {
                return Err(FactMiss::Syntax);
            }
            key.push_str("::");
            rest = more;
        } else {
            rest = tail;
            let word = part.as_token().ok_or(FactMiss::Syntax)?.text();
            key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
            continue;
        }
        let (name, suffix) = rest.split_first().ok_or(FactMiss::Syntax)?;
        let word = name.as_token().ok_or(FactMiss::Syntax)?.text();
        key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
        rest = suffix;
    }
    (!key.is_empty()).then_some(key).ok_or(FactMiss::Syntax)
}

/// Build one canonical `DecorationItem` leaf preserving decoded string contents.
fn attr_leaf(
    mut key: String,
    payload: AttrPayload<'_>,
    range: TextRange,
) -> Result<SyntaxItem, FactMiss> {
    if let AttrPayload::Literal(value) = payload {
        if !value.kind().is_literal()
            && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
        {
            return Err(FactMiss::Syntax);
        }
        if let Some(string) = StringToken::cast(value.as_token().ok_or(FactMiss::Syntax)?.clone()) {
            key.push('=');
            let decoded = string.value().map_err(|_error| FactMiss::Syntax)?;
            key.push_str(&decoded);
        }
    }
    Ok(SyntaxItem {
        key: SyntaxItemKey::Text(key.into_boxed_str()),
        span: ByteSpan {
            start: u32::from(range.start()).into(),
            end: u32::from(range.end()).into(),
        },
    })
}

/// Enumerate comma-separated metadata members inside an attribute token tree.
fn attr_members(
    tree: &TokenTree,
    parent: &str,
    result: &mut Vec<SyntaxItem>,
) -> Result<(), FactMiss> {
    let children: Vec<_> = tree
        .syntax()
        .children_with_tokens()
        .filter(|part| !part.kind().is_trivia())
        .collect();
    let [open, inner @ .., close] = children.as_slice() else {
        return Err(FactMiss::Syntax);
    };
    if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
        return Err(FactMiss::Syntax);
    }
    for parts in inner.split(|part| part.kind() == SyntaxKind::COMMA) {
        if parts.is_empty() {
            continue;
        }
        let first = parts.first().ok_or(FactMiss::Syntax)?;
        let last = parts.last().ok_or(FactMiss::Syntax)?;
        if parts.len() == 1
            && (first.kind().is_literal()
                || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
        {
            continue;
        }
        let (path, payload, group) = match parts {
            [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => {
                (prefix, AttrPayload::Literal(value), None)
            }
            [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => (
                prefix,
                AttrPayload::Path,
                Some(
                    TokenTree::cast(item.as_node().ok_or(FactMiss::Syntax)?.clone())
                        .ok_or(FactMiss::Syntax)?,
                ),
            ),
            path => (path, AttrPayload::Path, None),
        };
        let mut key = parent.to_owned();
        key.push('/');
        key.push_str(&attr_path_key(path)?);
        if let Some(list) = group {
            attr_members(&list, &key, result)?;
        } else {
            result.push(attr_leaf(
                key,
                payload,
                first.text_range().cover(last.text_range()),
            )?);
        }
    }
    Ok(())
}

/// Enumerate all canonical decoration items from an attribute node.
fn decoration_items(attr: &Attr) -> Result<Vec<SyntaxItem>, FactMiss> {
    let mut meta = attr.meta().ok_or(FactMiss::Syntax)?;
    if let Meta::UnsafeMeta(wrapper) = meta {
        meta = wrapper.meta().ok_or(FactMiss::Syntax)?;
    }
    let mut key = String::new();
    for token in meta
        .path()
        .ok_or(FactMiss::Syntax)?
        .syntax()
        .descendants_with_tokens()
        .filter_map(NodeOrToken::into_token)
    {
        if !token.kind().is_trivia() {
            key.push_str(
                token
                    .text()
                    .strip_prefix(RAW_PREFIX)
                    .unwrap_or(token.text()),
            );
        }
    }
    let mut items = Vec::new();
    match meta {
        Meta::TokenTreeMeta(list) => attr_members(
            &list.token_tree().ok_or(FactMiss::Syntax)?,
            &key,
            &mut items,
        )?,
        Meta::PathMeta(_) => items.push(attr_leaf(
            key,
            AttrPayload::Path,
            attr.syntax().text_range(),
        )?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr().ok_or(FactMiss::Syntax)? else {
                return Err(FactMiss::Syntax);
            };
            items.push(attr_leaf(
                key,
                AttrPayload::Literal(&literal.token().into()),
                attr.syntax().text_range(),
            )?);
        }
        Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => {
            return Err(FactMiss::Syntax);
        }
    }
    Ok(items)
}

/// Extract a lexical fact for a direct literal token (`INT_NUMBER`, `FLOAT_NUMBER`, `STRING`).
pub(super) fn token_fact(
    source: &str,
    token: SyntaxToken,
    property: SyntaxProperty,
) -> SyntaxValue {
    let start = usize::try_from(u32::from(token.span.start)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(token.span.end)).unwrap_or(usize::MAX);
    let Some(text) = source.get(start..end) else {
        return SyntaxValue::Absent;
    };
    let parsed = Expr::parse(text, Edition::CURRENT);
    if !parsed.errors().is_empty() {
        return SyntaxValue::Absent;
    }
    let Some(Expr::Literal(literal)) = Expr::cast(parsed.syntax_node()) else {
        return SyntaxValue::Absent;
    };
    let result = if property == SyntaxProperty::NumericValue {
        signed_integer(Expr::Literal(literal)).map(|value| SyntaxValue::Number(value.into()))
    } else if property == SyntaxProperty::NumericOrder {
        numeric_order(Expr::Literal(literal))
    } else if matches!(
        property,
        SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericWidth
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericIntegerGroup
            | SyntaxProperty::NumericFractionGroup
            | SyntaxProperty::NumericIntegerLength
            | SyntaxProperty::NumericFractionLength
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
    ) {
        literal_fact(text, property, &literal.kind())
    } else {
        return SyntaxValue::Absent;
    };
    result.unwrap_or(SyntaxValue::Absent)
}

/// Extract numeric, range, or string literal properties from an expression or pattern node without reparsing.
fn expression_fact(green: &GreenData, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    if has_syntax_error(green) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = raw_kind(green.kind().0);
    if Pat::can_cast(raw)
        && matches!(
            property,
            SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
        )
    {
        let root = SyntaxNode::new_root(green.to_owned());
        let pat = Pat::cast(root).ok_or(FactMiss::Syntax)?;
        return pat_range_fact(pat, property);
    }
    if !Expr::can_cast(raw) {
        return Err(FactMiss::Inapplicable);
    }
    let root = SyntaxNode::new_root(green.to_owned());
    let expr = Expr::cast(root).ok_or(FactMiss::Syntax)?;
    if matches!(
        property,
        SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
    ) {
        let mut operand = expr;
        while let Expr::ParenExpr(group) = operand {
            operand = group.expr().ok_or(FactMiss::Syntax)?;
        }
        let value = if let Expr::RangeExpr(range) = operand {
            if property == SyntaxProperty::RangeStart {
                signed_integer(range.start().ok_or(FactMiss::Syntax)?)?
            } else if property == SyntaxProperty::RangeEnd {
                signed_integer(range.end().ok_or(FactMiss::Syntax)?)?
                    .checked_sub(i64::from(
                        range.op_kind().ok_or(FactMiss::Syntax)? == RangeOp::Exclusive,
                    ))
                    .ok_or(FactMiss::Overflow)?
            } else {
                return Err(FactMiss::Inapplicable);
            }
        } else {
            signed_integer(operand)?
        };
        return Ok(SyntaxValue::Number(value.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(expr);
    }
    let Expr::Literal(literal) = expr else {
        return Err(FactMiss::Inapplicable);
    };
    let text = literal.syntax().text().to_string();
    literal_fact(&text, property, &literal.kind())
}

/// Extract `RangeStart` / `RangeEnd` / `NumericValue` from a Rust pattern (`LiteralPat`, `RangePat`, `ParenPat`).
fn pat_range_fact(mut pat: Pat, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    while let Pat::ParenPat(group) = pat {
        pat = group.pat().ok_or(FactMiss::Syntax)?;
    }
    let value = if let Pat::RangePat(range) = pat {
        if property == SyntaxProperty::RangeStart {
            let start = range.start().ok_or(FactMiss::Syntax)?;
            let SyntaxValue::Number(num) = pat_range_fact(start, SyntaxProperty::NumericValue)?
            else {
                return Err(FactMiss::Inapplicable);
            };
            i64::from(num)
        } else if property == SyntaxProperty::RangeEnd {
            let end = range.end().ok_or(FactMiss::Syntax)?;
            let SyntaxValue::Number(num) = pat_range_fact(end, SyntaxProperty::NumericValue)?
            else {
                return Err(FactMiss::Inapplicable);
            };
            i64::from(num)
                .checked_sub(i64::from(
                    range.op_kind().ok_or(FactMiss::Syntax)? == RangeOp::Exclusive,
                ))
                .ok_or(FactMiss::Overflow)?
        } else {
            return Err(FactMiss::Inapplicable);
        }
    } else if let Pat::LiteralPat(lit_pat) = pat {
        let literal = lit_pat.literal().ok_or(FactMiss::Syntax)?;
        let sign = if lit_pat.minus_token().is_some() {
            Signedness::Negative
        } else {
            Signedness::Positive
        };
        signed_literal(&literal, sign)?
    } else {
        return Err(FactMiss::Inapplicable);
    };
    Ok(SyntaxValue::Number(value.into()))
}

/// Extract literal string or numeric sub-properties.
fn literal_fact(
    text: &str,
    property: SyntaxProperty,
    kind: &LiteralKind,
) -> Result<SyntaxValue, FactMiss> {
    let flag = |value| SyntaxValue::Number(i64::from(value).into());
    let (radix, digits, suffix, form) = match kind {
        LiteralKind::String(string) => {
            if property == SyntaxProperty::StringRaw {
                return Ok(flag(text.starts_with('r')));
            }
            if property == SyntaxProperty::StringEscaped {
                return Ok(flag(!text.starts_with('r') && text.contains('\\')));
            }
            if property != SyntaxProperty::StringDecoded {
                return Err(FactMiss::Inapplicable);
            }
            let decoded = string.value().map_err(|_error| FactMiss::Inapplicable)?;
            return Ok(SyntaxValue::Text(decoded.as_ref().into()));
        }
        LiteralKind::IntNumber(number) => {
            let (prefix, digits, suffix) = number.split_into_parts();
            let radix = if prefix.is_empty() {
                10_i64
            } else {
                i64::from(
                    BASES
                        .iter()
                        .find(|(base, _)| *base == prefix)
                        .ok_or(FactMiss::Syntax)?
                        .1,
                )
            };
            (
                radix,
                digits,
                suffix,
                if matches!(suffix, F32_SUFFIX | F64_SUFFIX) {
                    NumericForm::Float
                } else {
                    NumericForm::Integer
                },
            )
        }
        LiteralKind::FloatNumber(number) => {
            let (digits, suffix) = number.split_into_parts();
            (10, digits, suffix, NumericForm::Float)
        }
        LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::Char(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Bool(_) => return Err(FactMiss::Inapplicable),
    };
    number_parts(radix, digits, suffix, form, property)
}

/// Extract grouped mantissa, radix, width, and suffix facts for a numeric literal.
fn number_parts(
    radix: i64,
    digits: &str,
    suffix: &str,
    form: NumericForm,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let core = if suffix.is_empty() {
        digits
    } else {
        digits.trim_end_matches('_')
    };
    let mantissa = if radix == 10 {
        core.split(['e', 'E']).next().ok_or(FactMiss::Syntax)?
    } else {
        core
    };
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digit_len = |part: &str| {
        i64::try_from(part.bytes().filter(|byte| *byte != b'_').count())
            .map(|size| SyntaxValue::Number(size.into()))
            .map_err(|_error| FactMiss::Inapplicable)
    };
    Ok(if property == SyntaxProperty::NumericIntegerGroup {
        group_size(integer.rsplit('_'))?
    } else if property == SyntaxProperty::NumericFractionGroup {
        group_size(fraction.split('_'))?
    } else if property == SyntaxProperty::NumericIntegerLength {
        digit_len(integer)?
    } else if property == SyntaxProperty::NumericFractionLength {
        digit_len(fraction)?
    } else if property == SyntaxProperty::NumericDigits {
        SyntaxValue::Text(digits.into())
    } else if property == SyntaxProperty::NumericSuffix {
        SyntaxValue::Text(suffix.into())
    } else if property == SyntaxProperty::NumericRadix {
        SyntaxValue::Number(radix.into())
    } else if property == SyntaxProperty::NumericFloat {
        SyntaxValue::Number(i64::from(form == NumericForm::Float).into())
    } else if property == SyntaxProperty::NumericWidth {
        let width = suffix
            .get(1..)
            .ok_or(FactMiss::Syntax)?
            .parse::<i64>()
            .map_err(|_error| FactMiss::Inapplicable)?;
        SyntaxValue::Number(width.into())
    } else {
        return Err(FactMiss::Inapplicable);
    })
}

/// Uniform digit-group width, `0` for ungrouped, or `-1` for irregular grouping.
fn group_size<'a>(mut groups: impl Iterator<Item = &'a str>) -> Result<SyntaxValue, FactMiss> {
    let width = groups.next().ok_or(FactMiss::Syntax)?.len();
    let mut groups = groups.peekable();
    if groups.peek().is_none() {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    while let Some(part) = groups.next() {
        if width == 0 || part.len() > width || (groups.peek().is_some() && part.len() != width) {
            return Ok(SyntaxValue::Number((-1_i64).into()));
        }
    }
    let size = i64::try_from(width).map_err(|_error| FactMiss::Inapplicable)?;
    Ok(SyntaxValue::Number(size.into()))
}

/// Compute lexical ordering key for signed integer or float expressions.
fn numeric_order(mut expr: Expr) -> Result<SyntaxValue, FactMiss> {
    let mut sign = Signedness::Positive;
    loop {
        if let Expr::ParenExpr(group) = expr {
            expr = group.expr().ok_or(FactMiss::Syntax)?;
        } else if let Expr::PrefixExpr(prefix) = expr {
            if prefix.op_kind() != Some(UnaryOp::Neg) {
                return Err(FactMiss::Inapplicable);
            }
            sign = match sign {
                Signedness::Positive => Signedness::Negative,
                Signedness::Negative => Signedness::Positive,
            };
            expr = prefix.expr().ok_or(FactMiss::Syntax)?;
        } else if let Expr::Literal(literal) = expr {
            let key = |domain, magnitude: u128| {
                let (tag, bits) = if sign == Signedness::Negative && magnitude > 0 {
                    ('0', !magnitude)
                } else {
                    ('1', magnitude)
                };
                format!("{domain}{tag}{bits:032x}")
            };
            let float = |text: &str, suffix| {
                let order = |precision| {
                    let value = match precision {
                        Some(F32_SUFFIX) => text.parse::<f32>().map(f64::from),
                        None | Some(F64_SUFFIX) => text.parse::<f64>(),
                        Some(_) => return Err(FactMiss::Inapplicable),
                    }
                    .map_err(|_error| FactMiss::Inapplicable)?;
                    Ok(key('f', u128::from(value.to_bits())))
                };
                Ok(SyntaxValue::FloatOrder {
                    key: order(suffix)?,
                    precision: match suffix {
                        None => FloatPrecision::Inferred(order(Some(F32_SUFFIX))?),
                        Some(F32_SUFFIX) => FloatPrecision::Single,
                        Some(F64_SUFFIX) => FloatPrecision::Double,
                        Some(_) => return Err(FactMiss::Inapplicable),
                    },
                })
            };
            return match literal.kind() {
                LiteralKind::IntNumber(n)
                    if matches!(n.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) =>
                {
                    float(&n.value_string(), n.suffix())
                }
                LiteralKind::FloatNumber(n) => float(&n.value_string(), n.suffix()),
                LiteralKind::IntNumber(n) => {
                    let value = n.value().map_err(|_error| FactMiss::Inapplicable)?;
                    Ok(SyntaxValue::Text(key('i', value).into()))
                }
                LiteralKind::Bool(_)
                | LiteralKind::Byte(_)
                | LiteralKind::Char(_)
                | LiteralKind::ByteString(_)
                | LiteralKind::CString(_)
                | LiteralKind::String(_) => Err(FactMiss::Inapplicable),
            };
        } else {
            return Err(FactMiss::Inapplicable);
        }
    }
}

/// Parse an integer expression (optionally negated) into the signed query domain.
fn signed_integer(expr: Expr) -> Result<i64, FactMiss> {
    let (literal, sign) = if let Expr::PrefixExpr(prefix) = expr {
        if prefix.op_kind().ok_or(FactMiss::Syntax)? != UnaryOp::Neg {
            return Err(FactMiss::Inapplicable);
        }
        (prefix.expr().ok_or(FactMiss::Syntax)?, Signedness::Negative)
    } else {
        (expr, Signedness::Positive)
    };
    let Expr::Literal(value) = literal else {
        return Err(FactMiss::Inapplicable);
    };
    signed_literal(&value, sign)
}

/// Parse one integer literal with explicit sign into the signed query domain.
fn signed_literal(value: &ra_ap_syntax::ast::Literal, sign: Signedness) -> Result<i64, FactMiss> {
    let LiteralKind::IntNumber(number) = value.kind() else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(number.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) {
        return Err(FactMiss::Inapplicable);
    }
    let magnitude = number
        .value()
        .map_err(|_error| FactMiss::Inapplicable)
        .and_then(|val| i128::try_from(val).map_err(|_error| FactMiss::Overflow))?;
    let signed = match sign {
        Signedness::Positive => magnitude,
        Signedness::Negative => -magnitude,
    };
    i64::try_from(signed).map_err(|_error| FactMiss::Overflow)
}

/// Lexical binding tracked while computing Rust `SyntaxProperty::QualifiedName`.
#[derive(Clone)]
enum RaBinding {
    /// Imported path introduced by a `use` declaration in lexical scope.
    Use(Box<str>),
    /// Item name (`fn`, `struct`, `const`, etc.) visible across nested items.
    Item,
    /// Local variable or parameter binding NOT captured by nested `fn` items.
    Local,
}

/// Lexical frame kind for Rust nested `fn` capture isolation.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum RaScopeKind {
    /// Block, module, or closure frame (inherits enclosing value locals).
    #[default]
    Block,
    /// `fn` item boundary (blocks enclosing value locals from leaking into nested `fn`).
    Function,
}

/// One lexical scope frame for Rust `SyntaxProperty::QualifiedName` with separate value and type/module namespaces.
#[derive(Default)]
struct RaScope {
    /// Whether this frame is a `fn` item boundary.
    kind: RaScopeKind,
    /// Value-namespace bindings (`let`, params, `fn`, `const`, `static`, `use`).
    values: std::collections::HashMap<Box<str>, RaBinding>,
    /// Type/module-namespace bindings (`use`, `mod`, `struct`, `enum`, `trait`, `type`).
    types: std::collections::HashMap<Box<str>, RaBinding>,
}

/// Alias target of a Rust `RENAME` node (`as foo` vs `as _`).
enum RenameTarget<'a> {
    /// No `as` rename clause present.
    None,
    /// Renamed to an explicit identifier (`as alias`).
    Alias(&'a str),
    /// Anonymous trait-only import (`as _`) — introduces no lexical name.
    Discard,
}

/// Collect scope-aware Rust `SyntaxProperty::QualifiedName` keyed by `(start, end)` byte span.
pub(super) fn collect_qualified_names(
    root: &GreenData,
    bom: u32,
) -> std::collections::HashMap<(u32, u32), Box<str>> {
    let mut out = std::collections::HashMap::new();
    let mut scopes = vec![RaScope::default()];
    precollect_container_bindings(root, &mut scopes);
    walk_ra_children(root, bom, &mut scopes, &mut out);
    out
}

/// Pre-collect direct `USE` imports and item declarations inside a Rust module or statement list.
fn precollect_container_bindings(container: &GreenData, scopes: &mut [RaScope]) {
    let Some(scope) = scopes.last_mut() else {
        return;
    };
    for child in container.children() {
        let NodeOrToken::Node(node) = child else {
            continue;
        };
        let kind = raw_kind(node.kind().0);
        if kind == SyntaxKind::USE {
            for item in node.children() {
                if let NodeOrToken::Node(tree) = item
                    && raw_kind(tree.kind().0) == SyntaxKind::USE_TREE
                {
                    collect_use_tree(tree, "", scope);
                }
            }
        } else if matches!(kind, SyntaxKind::FN | SyntaxKind::CONST | SyntaxKind::STATIC)
            && let Some(name) = direct_item_name(node)
        {
            let _prev = scope.values.insert(name.into(), RaBinding::Item);
        } else if matches!(
            kind,
            SyntaxKind::STRUCT
                | SyntaxKind::ENUM
                | SyntaxKind::TRAIT
                | SyntaxKind::TYPE_ALIAS
                | SyntaxKind::MODULE
        ) && let Some(name) = direct_item_name(node)
        {
            let _prev = scope.types.insert(name.into(), RaBinding::Item);
        } else {
            // Other container children do not introduce hoisted bindings.
        }
    }
}

/// Extract the direct `NAME` identifier of a Rust item node, if present.
fn direct_item_name(node: &GreenData) -> Option<&str> {
    for child in node.children() {
        if let NodeOrToken::Node(sub) = child
            && raw_kind(sub.kind().0) == SyntaxKind::NAME
        {
            for tok in sub.children() {
                if let NodeOrToken::Token(leaf_tok) = tok
                    && raw_kind(leaf_tok.kind().0) == SyntaxKind::IDENT
                {
                    return Some(leaf_tok.text());
                }
            }
        }
    }
    None
}

/// Bind all identifier pattern names inside `pat` as `RaBinding::Local` in the active scope.
fn bind_ra_pat(node: &GreenData, scopes: &mut [RaScope]) {
    let kind = raw_kind(node.kind().0);
    if kind == SyntaxKind::IDENT_PAT
        && let Some(name) = direct_item_name(node)
        && let Some(scope) = scopes.last_mut()
    {
        let _prev = scope.values.insert(name.into(), RaBinding::Local);
    }
    for child in node.children() {
        if let NodeOrToken::Node(sub) = child {
            let sub_kind = raw_kind(sub.kind().0);
            if matches!(
                sub_kind,
                SyntaxKind::IDENT_PAT
                    | SyntaxKind::TUPLE_PAT
                    | SyntaxKind::SLICE_PAT
                    | SyntaxKind::RECORD_PAT
                    | SyntaxKind::RECORD_PAT_FIELD_LIST
                    | SyntaxKind::RECORD_PAT_FIELD
                    | SyntaxKind::TUPLE_STRUCT_PAT
                    | SyntaxKind::OR_PAT
                    | SyntaxKind::REF_PAT
                    | SyntaxKind::BOX_PAT
                    | SyntaxKind::PAREN_PAT
                    | SyntaxKind::PARAM
            ) {
                bind_ra_pat(sub, scopes);
            }
        }
    }
}

/// Whether `kind` is a Rust pattern production.
const fn is_ra_pat_kind(kind: SyntaxKind) -> ryo_language::Flag {
    if matches!(
        kind,
        SyntaxKind::IDENT_PAT
            | SyntaxKind::WILDCARD_PAT
            | SyntaxKind::TUPLE_PAT
            | SyntaxKind::SLICE_PAT
            | SyntaxKind::RECORD_PAT
            | SyntaxKind::TUPLE_STRUCT_PAT
            | SyntaxKind::OR_PAT
            | SyntaxKind::REF_PAT
            | SyntaxKind::BOX_PAT
            | SyntaxKind::PAREN_PAT
            | SyntaxKind::PATH_PAT
            | SyntaxKind::LITERAL_PAT
            | SyntaxKind::RANGE_PAT
            | SyntaxKind::REST_PAT
            | SyntaxKind::CONST_BLOCK_PAT
            | SyntaxKind::DEREF_PAT
            | SyntaxKind::MACRO_PAT
    ) {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Walk direct children of `parent` maintaining exact byte offsets.
fn walk_ra_children(
    parent: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let mut cursor = start;
    for child in parent.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(node) = child {
            walk_ra_node(node, cursor, cursor.saturating_add(len), scopes, out);
        }
        cursor = cursor.saturating_add(len);
    }
}

/// Walk a Rust `FN` or `CLOSURE_EXPR` node with a parameter-binding scope frame.
fn walk_ra_param_scope(
    node: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let kind = if raw_kind(node.kind().0) == SyntaxKind::FN {
        RaScopeKind::Function
    } else {
        RaScopeKind::Block
    };
    scopes.push(RaScope {
        kind,
        ..RaScope::default()
    });
    let mut cursor = start;
    for child in node.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if raw_kind(sub.kind().0) == SyntaxKind::PARAM_LIST {
                walk_ra_children(sub, cursor, scopes, out);
                for param in sub.children() {
                    if let NodeOrToken::Node(param_node) = param {
                        bind_ra_pat(param_node, scopes);
                    }
                }
            } else {
                walk_ra_node(sub, cursor, cursor.saturating_add(len), scopes, out);
            }
        }
        cursor = cursor.saturating_add(len);
    }
    let _popped = scopes.pop();
}

/// Walk a Rust `LET_STMT` or `LET_EXPR`, visiting initializer/type before binding the pattern in scope.
fn walk_ra_let_binding(
    node: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let mut pat_node: Option<&GreenData> = None;
    let mut cursor = start;
    for child in node.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if is_ra_pat_kind(raw_kind(sub.kind().0)) == ryo_language::Flag::Raised
                && pat_node.is_none()
            {
                pat_node = Some(sub);
            } else {
                walk_ra_node(sub, cursor, cursor.saturating_add(len), scopes, out);
            }
        }
        cursor = cursor.saturating_add(len);
    }
    if let Some(pat) = pat_node {
        bind_ra_pat(pat, scopes);
    }
}

/// Walk a Rust `IF_EXPR`, scoping `if let` bindings strictly to the condition and then-branch.
fn walk_ra_if_expr(
    node: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    scopes.push(RaScope::default());
    let mut popped = ryo_language::Flag::Lowered;
    let mut cursor = start;
    for child in node.children() {
        let len = u32::from(child.text_len());
        match child {
            NodeOrToken::Token(tok)
                if raw_kind(tok.kind().0) == SyntaxKind::ELSE_KW
                    && popped == ryo_language::Flag::Lowered =>
            {
                let _frame = scopes.pop();
                popped = ryo_language::Flag::Raised;
            }
            NodeOrToken::Node(sub) => {
                walk_ra_node(sub, cursor, cursor.saturating_add(len), scopes, out);
            }
            NodeOrToken::Token(_) => {}
        }
        cursor = cursor.saturating_add(len);
    }
    if popped == ryo_language::Flag::Lowered {
        let _frame = scopes.pop();
    }
}

/// Walk a Rust `FOR_EXPR`, evaluating its iterable in outer scope before binding the loop pattern.
fn walk_ra_for_expr(
    node: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let mut pat_node: Option<&GreenData> = None;
    let mut block: Option<(&GreenData, u32, u32)> = None;
    let mut cursor = start;
    for child in node.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            let sub_kind = raw_kind(sub.kind().0);
            if is_ra_pat_kind(sub_kind) == ryo_language::Flag::Raised && pat_node.is_none() {
                pat_node = Some(sub);
            } else if sub_kind == SyntaxKind::BLOCK_EXPR {
                block = Some((sub, cursor, cursor.saturating_add(len)));
            } else {
                walk_ra_node(sub, cursor, cursor.saturating_add(len), scopes, out);
            }
        }
        cursor = cursor.saturating_add(len);
    }
    scopes.push(RaScope::default());
    if let Some(pat) = pat_node {
        bind_ra_pat(pat, scopes);
    }
    if let Some((body, b_start, b_end)) = block {
        walk_ra_node(body, b_start, b_end, scopes, out);
    }
    let _popped = scopes.pop();
}

/// Walk a Rust `MATCH_ARM` inside a pattern-binding scope frame.
fn walk_ra_match_arm(
    node: &GreenData,
    start: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    scopes.push(RaScope::default());
    let mut cursor = start;
    for child in node.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if is_ra_pat_kind(raw_kind(sub.kind().0)) == ryo_language::Flag::Raised {
                bind_ra_pat(sub, scopes);
            } else {
                walk_ra_node(sub, cursor, cursor.saturating_add(len), scopes, out);
            }
        }
        cursor = cursor.saturating_add(len);
    }
    let _popped = scopes.pop();
}

/// Recursively walk one Rust green node recording lexically scoped qualified names.
fn walk_ra_node(
    node: &GreenData,
    start: u32,
    end: u32,
    scopes: &mut Vec<RaScope>,
    out: &mut std::collections::HashMap<(u32, u32), Box<str>>,
) {
    let kind = raw_kind(node.kind().0);
    if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
        return;
    }
    if kind == SyntaxKind::PATH_EXPR {
        if let Some(resolved) = resolve_ra_path_expr(node, scopes, RaNamespace::Value) {
            let _prev = out.insert((start, end), resolved);
        }
        walk_ra_children(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::PATH_TYPE {
        if let Some(resolved) = resolve_ra_path_expr(node, scopes, RaNamespace::Type) {
            let _prev = out.insert((start, end), resolved);
        }
        walk_ra_children(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::PATH {
        if let Some(resolved) = resolve_ra_path(node, scopes, RaNamespace::Value) {
            let _val = out.entry((start, end)).or_insert(resolved);
        }
        walk_ra_children(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::MODULE {
        let mut cursor = start;
        for child in node.children() {
            let len = u32::from(child.text_len());
            if let NodeOrToken::Node(sub) = child
                && raw_kind(sub.kind().0) == SyntaxKind::ITEM_LIST
            {
                let mut mod_scopes = vec![RaScope::default()];
                precollect_container_bindings(sub, &mut mod_scopes);
                walk_ra_children(sub, cursor, &mut mod_scopes, out);
            }
            cursor = cursor.saturating_add(len);
        }
        return;
    }
    if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
        scopes.push(RaScope::default());
        precollect_container_bindings(node, scopes);
        walk_ra_children(node, start, scopes, out);
        let _popped = scopes.pop();
        return;
    }
    if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
        walk_ra_param_scope(node, start, scopes, out);
        return;
    }
    if matches!(kind, SyntaxKind::LET_STMT | SyntaxKind::LET_EXPR) {
        walk_ra_let_binding(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::IF_EXPR {
        walk_ra_if_expr(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::WHILE_EXPR {
        scopes.push(RaScope::default());
        walk_ra_children(node, start, scopes, out);
        let _popped = scopes.pop();
        return;
    }
    if kind == SyntaxKind::FOR_EXPR {
        walk_ra_for_expr(node, start, scopes, out);
        return;
    }
    if kind == SyntaxKind::MATCH_ARM {
        walk_ra_match_arm(node, start, scopes, out);
        return;
    }
    walk_ra_children(node, start, scopes, out);
}

/// Recursively flatten one `USE_TREE` (`a::b::{self, c as d, e as _}`) into both value and type namespaces.
fn collect_use_tree(tree: &GreenData, prefix: &str, scope: &mut RaScope) {
    let mut segs = Vec::new();
    let mut rename = RenameTarget::None;
    let mut nested = Vec::new();
    let mut is_star = false;
    for child in tree.children() {
        match child {
            NodeOrToken::Node(node) => {
                let kind = raw_kind(node.kind().0);
                if kind == SyntaxKind::PATH {
                    collect_path_segments(node, &mut segs);
                } else if kind == SyntaxKind::RENAME {
                    for part in node.children() {
                        match part {
                            NodeOrToken::Token(tok)
                                if raw_kind(tok.kind().0) == SyntaxKind::UNDERSCORE =>
                            {
                                rename = RenameTarget::Discard;
                            }
                            NodeOrToken::Node(name)
                                if raw_kind(name.kind().0) == SyntaxKind::NAME =>
                            {
                                for tok in name.children() {
                                    if let NodeOrToken::Token(leaf_tok) = tok
                                        && raw_kind(leaf_tok.kind().0) == SyntaxKind::IDENT
                                    {
                                        rename = RenameTarget::Alias(leaf_tok.text());
                                    }
                                }
                            }
                            NodeOrToken::Token(_) | NodeOrToken::Node(_) => {}
                        }
                    }
                } else if kind == SyntaxKind::USE_TREE_LIST {
                    for item in node.children() {
                        if let NodeOrToken::Node(sub) = item
                            && raw_kind(sub.kind().0) == SyntaxKind::USE_TREE
                        {
                            nested.push(sub);
                        }
                    }
                } else {
                    // Other children inside USE_TREE do not introduce aliases.
                }
            }
            NodeOrToken::Token(tok) => {
                if raw_kind(tok.kind().0) == SyntaxKind::STAR {
                    is_star = true;
                }
            }
        }
    }
    let joined = segs.join("::");
    let full = if prefix.is_empty() {
        joined
    } else if joined.is_empty() || joined == "self" {
        prefix.to_owned()
    } else {
        format!("{prefix}::{joined}")
    };
    if !nested.is_empty() {
        for sub in nested {
            collect_use_tree(sub, &full, scope);
        }
        return;
    }
    if is_star || full.is_empty() {
        return;
    }
    let local: Box<str> = match rename {
        RenameTarget::Discard => return,
        RenameTarget::Alias(alias) => alias.into(),
        RenameTarget::None => full.rsplit("::").next().unwrap_or(&full).into(),
    };
    let path_val: Box<str> = full.into_boxed_str();
    let _prev_val = scope
        .values
        .insert(local.clone(), RaBinding::Use(path_val.clone()));
    let _prev_ty = scope.types.insert(local, RaBinding::Use(path_val));
}

/// Extract ordered identifier/keyword segments from a Rust `PATH` green node.
fn collect_path_segments<'a>(path: &'a GreenData, out: &mut Vec<&'a str>) {
    for child in path.children() {
        if let NodeOrToken::Node(node) = child {
            let kind = raw_kind(node.kind().0);
            if kind == SyntaxKind::PATH {
                collect_path_segments(node, out);
            } else if kind == SyntaxKind::PATH_SEGMENT {
                for part in node.children() {
                    match part {
                        NodeOrToken::Node(name_ref) => {
                            if raw_kind(name_ref.kind().0) == SyntaxKind::NAME_REF {
                                for tok in name_ref.children() {
                                    if let NodeOrToken::Token(leaf_tok) = tok
                                        && matches!(
                                            raw_kind(leaf_tok.kind().0),
                                            SyntaxKind::IDENT
                                                | SyntaxKind::SELF_KW
                                                | SyntaxKind::SUPER_KW
                                                | SyntaxKind::CRATE_KW
                                        )
                                    {
                                        out.push(leaf_tok.text());
                                    }
                                }
                            }
                        }
                        NodeOrToken::Token(leaf_tok) => {
                            if matches!(
                                raw_kind(leaf_tok.kind().0),
                                SyntaxKind::SELF_KW | SyntaxKind::SUPER_KW | SyntaxKind::CRATE_KW
                            ) {
                                out.push(leaf_tok.text());
                            }
                        }
                    }
                }
            } else {
                // Other nodes inside PATH are not segment identifiers.
            }
        }
    }
}

/// Rust path lookup namespace (`PATH_EXPR` resolves single segments in values, `PATH_TYPE` in types).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RaNamespace {
    /// Expression / value namespace.
    Value,
    /// Type / module namespace.
    Type,
}

/// Resolve a Rust `PATH_EXPR` or `PATH_TYPE` node through active lexical scopes.
fn resolve_ra_path_expr(green: &GreenData, scopes: &[RaScope], ns: RaNamespace) -> Option<Box<str>> {
    let inner = green.children().find_map(|child| match child {
        NodeOrToken::Node(node) => (raw_kind(node.kind().0) == SyntaxKind::PATH).then_some(node),
        NodeOrToken::Token(_) => None,
    })?;
    resolve_ra_path(inner, scopes, ns)
}

/// Resolve a Rust `PATH` node through active lexical scopes, separating module/type prefixes from value locals.
fn resolve_ra_path(path_node: &GreenData, scopes: &[RaScope], ns: RaNamespace) -> Option<Box<str>> {
    let mut segs = Vec::new();
    collect_path_segments(path_node, &mut segs);
    let (&head, rest) = segs.split_first()?;
    let mut resolved_head = head;
    if rest.is_empty() && ns == RaNamespace::Value {
        let mut crossed_fn = ryo_language::Flag::Lowered;
        for scope in scopes.iter().rev() {
            if let Some(binding) = scope.values.get(head) {
                match binding {
                    RaBinding::Use(full) => {
                        resolved_head = full.as_ref();
                        break;
                    }
                    RaBinding::Item => {
                        resolved_head = head;
                        break;
                    }
                    RaBinding::Local if crossed_fn == ryo_language::Flag::Lowered => {
                        resolved_head = head;
                        break;
                    }
                    RaBinding::Local => {}
                }
            }
            if scope.kind == RaScopeKind::Function {
                crossed_fn = ryo_language::Flag::Raised;
            }
        }
    } else {
        for scope in scopes.iter().rev() {
            if let Some(binding) = scope.types.get(head) {
                match binding {
                    RaBinding::Use(full) => resolved_head = full.as_ref(),
                    RaBinding::Item | RaBinding::Local => resolved_head = head,
                }
                break;
            }
        }
    }
    if rest.is_empty() {
        return Some(resolved_head.into());
    }
    let mut out = String::from(resolved_head);
    for seg in rest {
        out.push_str("::");
        out.push_str(seg);
    }
    Some(out.into_boxed_str())
}
