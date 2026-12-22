//! Convert Rust grammar kinds and preserve original byte offsets during recovery.
use super::constants::CRLF;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{BASES, F32_SUFFIX, F64_SUFFIX};
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::Repaired;
use crate::domain::syntax::types::{
    DecodedLiteral, LexemeText, LiteralBuffer, LiteralInput, LiteralValue,
};
use crate::domain::tokens::types::Token;
use ra_ap_syntax::SyntaxKind;
use ra_ap_syntax::ast::{
    BinExpr, BinaryOp, Expr, FloatNumber, IntNumber, LiteralKind, RangeItem as _, RangeOp, UnaryOp,
};
use ra_ap_syntax::{AstNode as _, AstToken as _, Edition, NodeOrToken, WalkEvent};
use ryo_language::SyntaxProperty;
use ryo_language::author::types::ValidatedSource;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{ByteSpan, Offset};
use std::borrow::Cow;

/// Expands an exhaustive `const fn kind_of(SyntaxKind) -> Kind` mapping without a catch-all arm.
macro_rules! syntax_kind_map {
    (
        tokens { $( $tk_src:ident => $tk_dst:ident, )* }
        nodes { $( $nd_src:ident => $nd_dst:ident, )* }
        extras { $( $ex_src:ident ),* => $ex_dst:ident }
    ) => {
        /// The language's kind for the library's `kind`.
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

/// The text of `source`, replacing invalid UTF-8 bytes with `UNREADABLE` so byte offsets are preserved.
pub(super) fn repaired<'a>(source: &ValidatedSource<'a>, length: usize) -> Repaired<'a> {
    Repaired::from((
        source,
        ByteSpan {
            start: Offset::from(0),
            end: Offset::from(u32::try_from(length).unwrap_or(u32::MAX)),
        },
    ))
}

/// Syntax words retain quotes and escapes. Only literal readers request the value.
pub(super) fn string_value(input: LiteralInput<'_>) -> DecodedLiteral<'_> {
    LiteralSchema(input).into()
}

/// A Rust token with its original delimiters and a destination for normalized text.
struct LiteralSchema<'a>(LiteralInput<'a>);
impl<'a> From<LiteralSchema<'a>> for DecodedLiteral<'a> {
    fn from(LiteralSchema(LiteralInput(LexemeText(written), buffer)): LiteralSchema<'a>) -> Self {
        unescaped(written, buffer).map_or(Self::Missing, |text| {
            Self::Value(LiteralValue(Cow::Borrowed(text)))
        })
    }
}

/// Borrow plain literal contents or normalize into the worker's reusable buffer.
fn unescaped<'a>(written: &'a str, buffer: &'a mut LiteralBuffer) -> Option<&'a str> {
    let value = &mut buffer.0;
    value.clear();
    if let Some(raw) = written.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let mut inner = raw.get(hashes + 1..raw.len().checked_sub(hashes + 1)?)?;
        if !inner.contains(CRLF) {
            return Some(inner);
        }
        while let Some((line, rest)) = inner.split_once(CRLF) {
            value.push_str(line);
            value.push('\n');
            inner = rest;
        }
        value.push_str(inner);
        return Some(value);
    }
    let inner = written.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.contains(['\\', '\r']) {
        return Some(inner);
    }
    let mut valid = Some(());
    rustc_literal_escaper::unescape_str(inner, |_, character| match character {
        Ok(ch) => value.push(ch),
        Err(_) => valid = None,
    });
    valid?;
    Some(value)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
/// Grammar productions requiring right context before the first child.
pub(super) fn contextual(kind: SyntaxKind) -> Option<SyntaxKind> {
    matches!(
        kind,
        SyntaxKind::BIN_EXPR
            | SyntaxKind::PREFIX_EXPR
            | SyntaxKind::RANGE_EXPR
            | SyntaxKind::RANGE_PAT
            | SyntaxKind::IMPL
            | SyntaxKind::IF_EXPR
            | SyntaxKind::FOR_EXPR
            | SyntaxKind::WHILE_EXPR
            | SyntaxKind::STMT_LIST
    )
    .then_some(kind)
}

/// Encoded shape of a captured expression.
type ExpressionKey = String;
/// UTF-8 spelling of a captured production.
type Spelling = str;

/// Normalize token boundaries, integer magnitudes and transparent grouping.
fn expression_key(expr: &Expr) -> ExpressionKey {
    let mut key = String::new();
    for event in expr.syntax().preorder_with_tokens() {
        let token = match event {
            WalkEvent::Enter(NodeOrToken::Node(node)) => {
                if node.kind() != SyntaxKind::PAREN_EXPR {
                    key.push('(');
                }
                continue;
            }
            WalkEvent::Leave(NodeOrToken::Node(node)) => {
                if node.kind() != SyntaxKind::PAREN_EXPR {
                    key.push(')');
                }
                continue;
            }
            WalkEvent::Enter(NodeOrToken::Token(token)) => token,
            WalkEvent::Leave(NodeOrToken::Token(_)) => continue,
        };
        if token.kind().is_trivia()
            || (matches!(token.kind(), SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
                && token
                    .parent()
                    .is_some_and(|node| node.kind() == SyntaxKind::PAREN_EXPR))
        {
            continue;
        }
        if let Some(number) = IntNumber::cast(token.clone())
            && let Ok(value) = number.value()
        {
            key.push_str(&value.to_string());
        } else if let Some(number) = FloatNumber::cast(token.clone())
            && let Ok(value) = number.value_string().parse::<f64>()
        {
            key.push('f');
            key.push_str(&value.to_bits().to_string());
        } else {
            key.push_str(token.text());
        }
        key.push('\0');
    }
    key
}

/// Read a requested expression property from a captured production.
pub(super) fn expression_property(
    input: LexemeText<'_>,
    property: SyntaxProperty,
) -> Option<SyntaxValue> {
    let text = input.0;
    let flag = |value| SyntaxValue::Number(if value { 1_i64.into() } else { 0_i64.into() });
    let parsed = Expr::parse(text, Edition::CURRENT);
    if !parsed.errors().is_empty() {
        return None;
    }
    let expr = Expr::cast(parsed.syntax_node())?;
    if matches!(
        property,
        SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
    ) {
        let value = if let Expr::RangeExpr(range) = expr {
            if property == SyntaxProperty::RangeStart {
                integer(range.start()?)?
            } else if property == SyntaxProperty::RangeEnd {
                integer(range.end()?)?
                    .checked_sub(i64::from(range.op_kind()? == RangeOp::Exclusive))?
            } else {
                return None;
            }
        } else {
            integer(expr)?
        };
        return Some(SyntaxValue::Number(value.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(expr).map(SyntaxValue::Text);
    }
    if property == SyntaxProperty::ExpressionKey {
        return Some(SyntaxValue::Text(expression_key(&expr)));
    }
    if property == SyntaxProperty::ExpressionPure {
        return Some(flag(!expr.syntax().descendants().any(|node| {
            matches!(
                node.kind(),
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
            ) || BinExpr::cast(node)
                .is_some_and(|bin| matches!(bin.op_kind(), Some(BinaryOp::Assignment { .. })))
        })));
    }
    let Expr::Literal(literal) = expr else {
        return None;
    };
    literal_property(text, property, &literal.kind())
}

/// Decode literal components using the grammar's own token boundaries.
fn literal_property(
    text: &Spelling,
    property: SyntaxProperty,
    kind: &LiteralKind,
) -> Option<SyntaxValue> {
    let flag = |value| SyntaxValue::Number(if value { 1_i64.into() } else { 0_i64.into() });
    let (radix, digits, suffix, float) = match kind {
        LiteralKind::String(string) => {
            return Some(match property {
                SyntaxProperty::StringDecoded => {
                    let Ok(decoded) = string.value() else {
                        return None;
                    };
                    SyntaxValue::Text(decoded.into_owned())
                }
                SyntaxProperty::StringRaw => flag(text.starts_with('r')),
                SyntaxProperty::StringEscaped => {
                    flag(!text.starts_with('r') && text.contains('\\'))
                }
                SyntaxProperty::ExpressionKey
                | SyntaxProperty::ExpressionPure
                | SyntaxProperty::NumericRadix
                | SyntaxProperty::NumericOrder
                | SyntaxProperty::RangeStart
                | SyntaxProperty::NumericValue
                | SyntaxProperty::NumericDigits
                | SyntaxProperty::NumericSuffix
                | SyntaxProperty::NumericFloat
                | SyntaxProperty::NumericIntegerGroup
                | SyntaxProperty::NumericFractionGroup
                | SyntaxProperty::NumericIntegerLength
                | SyntaxProperty::NumericFractionLength
                | SyntaxProperty::RangeEnd
                | SyntaxProperty::NumericWidth
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::DecorationArguments => return None,
            });
        }
        LiteralKind::IntNumber(number) => {
            let (prefix, digits, suffix) = number.split_into_parts();
            let radix = if prefix.is_empty() {
                10_i64
            } else {
                i64::from(BASES.iter().find(|(base, _)| *base == prefix)?.1)
            };
            (
                radix,
                digits,
                suffix,
                matches!(suffix, F32_SUFFIX | F64_SUFFIX),
            )
        }
        LiteralKind::FloatNumber(number) => {
            let (digits, suffix) = number.split_into_parts();
            (10, digits, suffix, true)
        }
        LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::Char(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Bool(_) => return None,
    };
    number_parts(radix, digits, suffix, float, property)
}

/// Read the independently grouped parts of a mantissa.
fn number_parts(
    radix: Signed,
    digits: &Spelling,
    suffix: &Spelling,
    float: Floating,
    property: SyntaxProperty,
) -> Option<SyntaxValue> {
    let flag = |value| SyntaxValue::Number(if value { 1_i64.into() } else { 0_i64.into() });
    let core = if suffix.is_empty() {
        digits
    } else {
        digits.trim_end_matches('_')
    };
    let mantissa = if radix == 10 {
        core.split(['e', 'E']).next()?
    } else {
        core
    };
    let (integer, fraction) = mantissa
        .split_once('.')
        .unwrap_or((mantissa, Default::default()));
    let length = |part: &Spelling| {
        let Ok(size) = i64::try_from(part.bytes().filter(|digit| *digit != b'_').count()) else {
            return None;
        };
        Some(SyntaxValue::Number(size.into()))
    };
    Some(match property {
        SyntaxProperty::NumericIntegerGroup => group_size(integer.rsplit('_'))?,
        SyntaxProperty::NumericFractionGroup => group_size(fraction.split('_'))?,
        SyntaxProperty::NumericIntegerLength => length(integer)?,
        SyntaxProperty::NumericFractionLength => length(fraction)?,
        SyntaxProperty::NumericDigits => SyntaxValue::Text(digits.to_owned()),
        SyntaxProperty::NumericSuffix => SyntaxValue::Text(suffix.to_owned()),
        SyntaxProperty::NumericRadix => SyntaxValue::Number(radix.into()),
        SyntaxProperty::NumericFloat => flag(float),
        SyntaxProperty::NumericWidth => {
            let Ok(width) = suffix.get(1..)?.parse::<i64>() else {
                return None;
            };
            SyntaxValue::Number(width.into())
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericValue
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::DecorationArguments => return None,
    })
}

/// A positive group width, zero for an ungrouped component, or minus one
/// for an irregular sequence. The outermost group may be shorter.
fn group_size<'a>(mut groups: impl Iterator<Item = &'a Spelling>) -> Option<SyntaxValue> {
    let width = groups.next()?.len();
    let mut groups = groups.peekable();
    if groups.peek().is_none() {
        return Some(SyntaxValue::Number(0_i64.into()));
    }
    while let Some(part) = groups.next() {
        if width == 0 || part.len() > width || (groups.peek().is_some() && part.len() != width) {
            return Some(SyntaxValue::Number((-1_i64).into()));
        }
    }
    let Ok(size) = i64::try_from(width) else {
        return None;
    };
    Some(SyntaxValue::Number(size.into()))
}

/// Numeric ordering is lexical within each scalar domain. Flip negative
/// magnitudes so that a larger magnitude sorts before a smaller one.
fn numeric_order(mut expr: Expr) -> Option<ExpressionKey> {
    let mut negative = false;
    loop {
        if let Expr::ParenExpr(group) = expr {
            expr = group.expr()?;
        } else if let Expr::PrefixExpr(prefix) = expr {
            if prefix.op_kind() != Some(UnaryOp::Neg) {
                return None;
            }
            negative = !negative;
            expr = prefix.expr()?;
        } else if let Expr::Literal(literal) = expr {
            let (domain, magnitude) = match literal.kind() {
                LiteralKind::IntNumber(number) => {
                    let Ok(value) = number.value() else {
                        return None;
                    };
                    ('i', value)
                }
                LiteralKind::FloatNumber(number) => ('f', {
                    let Ok(value) = number.value_string().parse::<f64>() else {
                        return None;
                    };
                    u128::from(value.to_bits())
                }),
                LiteralKind::Bool(_)
                | LiteralKind::Byte(_)
                | LiteralKind::Char(_)
                | LiteralKind::ByteString(_)
                | LiteralKind::CString(_)
                | LiteralKind::String(_) => return None,
            };
            let (sign, bits) = if negative && magnitude > 0 {
                ('0', !magnitude)
            } else {
                ('1', magnitude)
            };
            return Some(format!("{domain}{sign}{bits:032x}"));
        } else {
            return None;
        }
    }
}

/// Read a signed scalar or endpoint in the query integer domain.
fn integer(expr: Expr) -> Option<Signed> {
    let (literal, negative) = if let Expr::PrefixExpr(prefix) = expr {
        if prefix.op_kind()? != UnaryOp::Neg {
            return None;
        }
        (prefix.expr()?, true)
    } else {
        (expr, false)
    };
    let Expr::Literal(value) = literal else {
        return None;
    };
    let LiteralKind::IntNumber(number) = value.kind() else {
        return None;
    };
    let Ok(unsigned) = number.value() else {
        return None;
    };
    let Ok(magnitude) = i128::try_from(unsigned) else {
        return None;
    };
    let Ok(integer) = i64::try_from(if negative { -magnitude } else { magnitude }) else {
        return None;
    };
    Some(integer)
}

/// Integral property domain.
type Signed = i64;
/// True for a floating-point spelling.
type Floating = bool;
