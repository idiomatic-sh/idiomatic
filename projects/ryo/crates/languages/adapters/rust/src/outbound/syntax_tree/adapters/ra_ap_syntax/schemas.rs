//! Convert Rust grammar kinds and preserve original byte offsets during recovery.
use super::types::{NumericPrecision, RowanEffect, ScalarFailure, ScalarForm, Sign};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{BASES, F32_SUFFIX, F64_SUFFIX};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ra_ap_syntax::ast::{BinExpr, BinaryOp, Expr, LiteralKind, RangeItem as _, RangeOp, UnaryOp};
use ra_ap_syntax::{AstNode as _, SyntaxNode};
use ra_ap_syntax::{
    AstToken as _, NodeOrToken, SyntaxKind, WalkEvent,
    ast::{FloatNumber, IntNumber},
};
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, LiteralKey};
use ryo_language::walk::concepts::syntax_stream::schema::{FloatPrecision, SyntaxValue};
/// Parser kind awaiting conversion.
struct GrammarSchema(SyntaxKind);
impl From<GrammarSchema> for Kind {
    fn from(GrammarSchema(kind): GrammarSchema) -> Self {
        kind_of(kind)
    }
}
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
/// UTF-8 spelling of a captured production.
type Spelling = str;

/// Read a requested expression property from a captured production.
pub(super) fn expression_property(
    expr: Expr,
    text: &Spelling,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ScalarFailure> {
    if matches!(
        property,
        SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
    ) {
        let mut operand = expr;
        while let Expr::ParenExpr(group) = operand {
            operand = group.expr().ok_or(ScalarFailure::Syntax)?;
        }
        let value = if let Expr::RangeExpr(range) = operand {
            if property == SyntaxProperty::RangeStart {
                integer(range.start().ok_or(ScalarFailure::Syntax)?)?
            } else if property == SyntaxProperty::RangeEnd {
                integer(range.end().ok_or(ScalarFailure::Syntax)?)?
                    .checked_sub(i64::from(
                        range.op_kind().ok_or(ScalarFailure::Syntax)? == RangeOp::Exclusive,
                    ))
                    .ok_or(ScalarFailure::Number)?
            } else {
                return Err(ScalarFailure::Inapplicable);
            }
        } else {
            integer(operand)?
        };
        return Ok(SyntaxValue::Number(value.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(expr);
    }
    let Expr::Literal(literal) = expr else {
        return Err(ScalarFailure::Inapplicable);
    };
    literal_property(text, property, &literal.kind())
}

/// Decode literal components using the grammar's own token boundaries.
fn literal_property(
    text: &Spelling,
    property: SyntaxProperty,
    kind: &LiteralKind,
) -> Result<SyntaxValue, ScalarFailure> {
    let (radix, digits, suffix, float) = match kind {
        LiteralKind::String(string) => {
            if property == SyntaxProperty::StringRaw {
                return Ok(SyntaxValue::Number(i64::from(text.starts_with('r')).into()));
            }
            if property == SyntaxProperty::StringEscaped {
                return Ok(SyntaxValue::Number(
                    i64::from(!text.starts_with('r') && text.contains('\\')).into(),
                ));
            }
            if property != SyntaxProperty::StringDecoded {
                return Err(ScalarFailure::Inapplicable);
            }
            let Ok(decoded) = string.value() else {
                return Err(ScalarFailure::Inapplicable);
            };
            return Ok(SyntaxValue::Text(decoded.into_owned()));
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
                        .ok_or(ScalarFailure::Syntax)?
                        .1,
                )
            };
            (
                radix,
                digits,
                suffix,
                if matches!(suffix, F32_SUFFIX | F64_SUFFIX) {
                    ScalarForm::Float
                } else {
                    ScalarForm::Integer
                },
            )
        }
        LiteralKind::FloatNumber(number) => {
            let (digits, suffix) = number.split_into_parts();
            (10, digits, suffix, ScalarForm::Float)
        }
        LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::Char(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Bool(_) => return Err(ScalarFailure::Inapplicable),
    };
    number_parts(radix, digits, suffix, float, property)
}

/// Read the independently grouped parts of a mantissa.
fn number_parts(
    radix: Signed,
    digits: &Spelling,
    suffix: &Spelling,
    float: ScalarForm,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ScalarFailure> {
    let core = if suffix.is_empty() {
        digits
    } else {
        digits.trim_end_matches('_')
    };
    let mantissa = if radix == 10 {
        core.split(['e', 'E']).next().ok_or(ScalarFailure::Syntax)?
    } else {
        core
    };
    let (integer, fraction) = mantissa
        .split_once('.')
        .unwrap_or((mantissa, Default::default()));
    let length = |part: &Spelling| {
        let Ok(size) = i64::try_from(part.bytes().filter(|digit| *digit != b'_').count()) else {
            return Err(ScalarFailure::Inapplicable);
        };
        Ok(SyntaxValue::Number(size.into()))
    };
    Ok(match property {
        SyntaxProperty::NumericIntegerGroup => group_size(integer.rsplit('_'))?,
        SyntaxProperty::NumericFractionGroup => group_size(fraction.split('_'))?,
        SyntaxProperty::NumericIntegerLength => length(integer)?,
        SyntaxProperty::NumericFractionLength => length(fraction)?,
        SyntaxProperty::NumericDigits => SyntaxValue::Text(digits.to_owned()),
        SyntaxProperty::NumericSuffix => SyntaxValue::Text(suffix.to_owned()),
        SyntaxProperty::NumericRadix => SyntaxValue::Number(radix.into()),
        SyntaxProperty::NumericFloat => {
            SyntaxValue::Number(i64::from(float == ScalarForm::Float).into())
        }
        SyntaxProperty::NumericWidth => {
            let Ok(width) = suffix.get(1..).ok_or(ScalarFailure::Syntax)?.parse::<i64>() else {
                return Err(ScalarFailure::Inapplicable);
            };
            SyntaxValue::Number(width.into())
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::FlowPath
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::PatternClass
        | SyntaxProperty::DecorationArguments => return Err(ScalarFailure::Inapplicable),
    })
}

/// A positive group width, zero for an ungrouped component, or minus one
/// for an irregular sequence. The outermost group may be shorter.
fn group_size<'a>(
    mut groups: impl Iterator<Item = &'a Spelling>,
) -> Result<SyntaxValue, ScalarFailure> {
    let width = groups.next().ok_or(ScalarFailure::Syntax)?.len();
    let mut groups = groups.peekable();
    if groups.peek().is_none() {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    while let Some(part) = groups.next() {
        if width == 0 || part.len() > width || (groups.peek().is_some() && part.len() != width) {
            return Ok(SyntaxValue::Number((-1_i64).into()));
        }
    }
    let Ok(size) = i64::try_from(width) else {
        return Err(ScalarFailure::Inapplicable);
    };
    Ok(SyntaxValue::Number(size.into()))
}

/// Numeric ordering is lexical within each scalar domain. Flip negative
/// magnitudes so that a larger magnitude sorts before a smaller one.
fn numeric_order(mut expr: Expr) -> Result<SyntaxValue, ScalarFailure> {
    let mut polarity = Sign::Positive;
    loop {
        if let Expr::ParenExpr(group) = expr {
            expr = group.expr().ok_or(ScalarFailure::Syntax)?;
        } else if let Expr::PrefixExpr(prefix) = expr {
            if prefix.op_kind() != Some(UnaryOp::Neg) {
                return Err(ScalarFailure::Inapplicable);
            }
            polarity = match polarity {
                Sign::Positive => Sign::Negative,
                Sign::Negative => Sign::Positive,
            };
            expr = prefix.expr().ok_or(ScalarFailure::Syntax)?;
        } else if let Expr::Literal(literal) = expr {
            let key = |domain, magnitude: u128| {
                let (sign, bits) = if polarity == Sign::Negative && magnitude > 0 {
                    ('0', !magnitude)
                } else {
                    ('1', magnitude)
                };
                format!("{domain}{sign}{bits:032x}")
            };
            let float = |text: &Spelling, suffix: &Spelling| {
                let precision = match suffix {
                    "" => NumericPrecision::Inferred,
                    F32_SUFFIX => NumericPrecision::Single,
                    F64_SUFFIX => NumericPrecision::Double,
                    _suffix => return Err(ScalarFailure::Inapplicable),
                };
                let order = |width| {
                    let value = match width {
                        NumericPrecision::Single => text.parse::<f32>().map(f64::from),
                        NumericPrecision::Inferred | NumericPrecision::Double => {
                            text.parse::<f64>()
                        }
                    };
                    let Ok(value) = value else {
                        return Err(ScalarFailure::Inapplicable);
                    };
                    Ok(key('f', u128::from(value.to_bits())))
                };
                Ok(SyntaxValue::FloatOrder {
                    key: order(precision)?,
                    precision: match precision {
                        NumericPrecision::Inferred => {
                            FloatPrecision::Inferred(order(NumericPrecision::Single)?)
                        }
                        NumericPrecision::Single => FloatPrecision::Single,
                        NumericPrecision::Double => FloatPrecision::Double,
                    },
                })
            };
            return match literal.kind() {
                LiteralKind::IntNumber(n)
                    if matches!(n.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) =>
                {
                    float(&n.value_string(), n.split_into_parts().2)
                }
                LiteralKind::FloatNumber(n) => float(&n.value_string(), n.split_into_parts().1),
                LiteralKind::IntNumber(n) => {
                    let Ok(value) = n.value() else {
                        return Err(ScalarFailure::Inapplicable);
                    };
                    Ok(SyntaxValue::Text(key('i', value)))
                }
                LiteralKind::Bool(_)
                | LiteralKind::Byte(_)
                | LiteralKind::Char(_)
                | LiteralKind::ByteString(_)
                | LiteralKind::CString(_)
                | LiteralKind::String(_) => Err(ScalarFailure::Inapplicable),
            };
        } else {
            return Err(ScalarFailure::Inapplicable);
        }
    }
}

/// Read a signed scalar or endpoint in the query integer domain.
fn integer(expr: Expr) -> Result<Signed, ScalarFailure> {
    let (literal, polarity) = if let Expr::PrefixExpr(prefix) = expr {
        if prefix.op_kind().ok_or(ScalarFailure::Syntax)? != UnaryOp::Neg {
            return Err(ScalarFailure::Inapplicable);
        }
        (prefix.expr().ok_or(ScalarFailure::Syntax)?, Sign::Negative)
    } else {
        (expr, Sign::Positive)
    };
    let Expr::Literal(value) = literal else {
        return Err(ScalarFailure::Inapplicable);
    };
    let LiteralKind::IntNumber(number) = value.kind() else {
        return Err(ScalarFailure::Inapplicable);
    };
    if matches!(number.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) {
        return Err(ScalarFailure::Inapplicable);
    }
    let Ok(Ok(magnitude)) = number.value().map(i128::try_from) else {
        return Err(ScalarFailure::Inapplicable);
    };
    i64::try_from(if polarity == Sign::Negative {
        -magnitude
    } else {
        magnitude
    })
    .map_err(|_error| ScalarFailure::Number)
}

/// Classify just the current production. The document folds children once.
pub(super) fn local_effect(node: SyntaxNode) -> RowanEffect {
    if matches!(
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
    {
        RowanEffect::Observable
    } else {
        RowanEffect::Pure
    }
}
/// Encode structural delimiters and literal constraints from live Rowan events.
pub(super) fn expression_key(node: &SyntaxNode) -> SyntaxValue {
    if !Expr::can_cast(node.kind()) {
        return SyntaxValue::Absent;
    }
    let mut key = String::new();
    let mut literals = Vec::new();
    for event in node.preorder_with_tokens() {
        match event {
            WalkEvent::Enter(NodeOrToken::Node(child))
                if child.kind() != SyntaxKind::PAREN_EXPR =>
            {
                key.push('(');
            }
            WalkEvent::Leave(NodeOrToken::Node(child))
                if child.kind() != SyntaxKind::PAREN_EXPR =>
            {
                key.push(')');
            }
            WalkEvent::Enter(NodeOrToken::Token(token))
                if !token.kind().is_trivia()
                    && token
                        .parent()
                        .is_none_or(|child| child.kind() != SyntaxKind::PAREN_EXPR) =>
            {
                if let Some(num) = IntNumber::cast(token.clone()) {
                    let Ok(value) = num.value() else {
                        return SyntaxValue::Absent;
                    };
                    key.push_str(&value.to_string());
                    literals.push(LiteralKey::Integer(num.split_into_parts().2.into()));
                } else if let Some(num) = FloatNumber::cast(token.clone()) {
                    let (digits, suffix) = num.split_into_parts();
                    let digits = digits.replace('_', "");
                    let (Ok(wide), Ok(narrow)) = (digits.parse::<f64>(), digits.parse::<f32>())
                    else {
                        return SyntaxValue::Absent;
                    };
                    let narrow = f64::from(narrow).to_bits();
                    literals.push(match suffix {
                        F32_SUFFIX => LiteralKey::Single(narrow),
                        F64_SUFFIX => LiteralKey::Double(wide.to_bits()),
                        "" => LiteralKey::Inferred(wide.to_bits(), narrow),
                        _suffix => return SyntaxValue::Absent,
                    });
                    key.push('#');
                } else {
                    key.push_str(token.text());
                }
                key.push('\0');
            }
            WalkEvent::Enter(_) | WalkEvent::Leave(_) => {}
        }
    }
    SyntaxValue::Expression(ExpressionKey {
        shape: key.into(),
        literals: literals.into(),
    })
}
/// Integral property domain.
type Signed = i64;
#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Closing delimiter of a Rust block comment.
pub(super) const BLOCK_CLOSE: &[u8] = b"*/";
