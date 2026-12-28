//! Exhaustive O(1) mapping from `ruff_python_ast::NodeKind` / `AnyNodeRef` to Ryo Python kinds.

use super::super::types::StringContext;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNode};
use ryo_language::KindBits;

/// Expands exhaustive single-table O(1) `map_ruff_node_bits` and `map_ruff_node` functions.
macro_rules! node_kind_map {
    (
        nodes { $( $nd_src:ident => $nd_dst:ident, )* }
        node_groups { $( [ $( $ng_src:ident ),+ $(,)? ] => $ng_dst:ident, )* }
        extras { $( $ex_src:ident => $ex_dst:ident, )* }
        extra_groups { $( [ $( $eg_src:ident ),+ $(,)? ] => $eg_dst:ident, )* }
    ) => {
        /// Exhaustively map `ruff_python_ast::NodeKind` directly to compile-time `KindBits`.
        #[inline]
        const fn map_ruff_node_bits(kind: RuffNode, strings: StringContext) -> KindBits {
            match kind {
                $( RuffNode::$nd_src => const {
                    syntax_types::kind_bits(Kind::Node(Node::$nd_dst))
                }, )*
                $( $( RuffNode::$ng_src )|+ => const {
                    syntax_types::kind_bits(Kind::Node(Node::$ng_dst))
                }, )*
                $( RuffNode::$ex_src => const {
                    syntax_types::kind_bits(Kind::Extra(Extra::$ex_dst))
                }, )*
                $( $( RuffNode::$eg_src )|+ => const {
                    syntax_types::kind_bits(Kind::Extra(Extra::$eg_dst))
                }, )*
                RuffNode::InterpolatedElement => match strings {
                    StringContext::Template => {
                        const { syntax_types::kind_bits(Kind::Node(Node::Interpolation)) }
                    }
                    StringContext::Formatted => {
                        const { syntax_types::kind_bits(Kind::Node(Node::FormattedValue)) }
                    }
                },
            }
        }

        /// Exhaustively map `ruff_python_ast::NodeKind` into Ryo's Python `Kind` vocabulary.
        #[inline]
        pub(in super::super) const fn map_ruff_node(kind: RuffNode, strings: StringContext) -> Kind {
            match kind {
                $( RuffNode::$nd_src => Kind::Node(Node::$nd_dst), )*
                $( $( RuffNode::$ng_src )|+ => Kind::Node(Node::$ng_dst), )*
                $( RuffNode::$ex_src => Kind::Extra(Extra::$ex_dst), )*
                $( $( RuffNode::$eg_src )|+ => Kind::Extra(Extra::$eg_dst), )*
                RuffNode::InterpolatedElement => match strings {
                    StringContext::Template => Kind::Node(Node::Interpolation),
                    StringContext::Formatted => Kind::Node(Node::FormattedValue),
                },
            }
        }
    };
}

node_kind_map! {
    nodes {
        ModModule => Module,
        ModExpression => Expression,
        StmtFunctionDef => FunctionDef,
        StmtClassDef => ClassDef,
        StmtReturn => Return,
        StmtDelete => Delete,
        StmtTypeAlias => TypeAlias,
        StmtAssign => Assign,
        StmtAugAssign => AugAssign,
        StmtAnnAssign => AnnAssign,
        StmtFor => For,
        StmtWhile => While,
        StmtIf => If,
        StmtWith => With,
        StmtMatch => Match,
        StmtRaise => Raise,
        StmtTry => Try,
        StmtAssert => Assert,
        StmtImport => Import,
        StmtImportFrom => ImportFrom,
        StmtGlobal => Global,
        StmtNonlocal => Nonlocal,
        StmtExpr => Expr,
        StmtPass => Pass,
        StmtBreak => Break,
        StmtContinue => Continue,
        ExceptHandlerExceptHandler => ExceptHandler,
        PatternMatchValue => MatchValue,
        PatternMatchSingleton => MatchSingleton,
        PatternMatchSequence => MatchSequence,
        PatternMatchMapping => MatchMapping,
        PatternMatchClass => MatchClass,
        PatternMatchStar => MatchStar,
        PatternMatchAs => MatchAs,
        PatternMatchOr => MatchOr,
        TypeParamTypeVar => TypeVar,
        TypeParamTypeVarTuple => TypeVarTuple,
        TypeParamParamSpec => ParamSpec,
        Comprehension => Comprehension,
        Parameters => Arguments,
        Parameter => Arg,
        Keyword => Keyword,
        Alias => Alias,
        WithItem => Withitem,
        MatchCase => MatchCase,
        ExprBoolOp => BoolOp,
        ExprNamed => NamedExpr,
        ExprBinOp => BinOp,
        ExprUnaryOp => UnaryOp,
        ExprLambda => Lambda,
        ExprIf => IfExp,
        ExprDict => Dict,
        ExprSet => Set,
        ExprListComp => ListComp,
        ExprSetComp => SetComp,
        ExprDictComp => DictComp,
        ExprGenerator => GeneratorExp,
        ExprAwait => Await,
        ExprYield => Yield,
        ExprYieldFrom => YieldFrom,
        ExprCompare => Compare,
        ExprCall => Call,
        ExprTString => TemplateStr,
        ExprAttribute => Attribute,
        ExprSubscript => Subscript,
        ExprStarred => Starred,
        ExprName => Name,
        ExprList => List,
        ExprTuple => Tuple,
        ExprSlice => Slice,
    }
    node_groups {
        [ExprFString, InterpolatedStringFormatSpec] => JoinedStr,
        [
            ExprStringLiteral,
            ExprBytesLiteral,
            ExprNumberLiteral,
            ExprBooleanLiteral,
            ExprNoneLiteral,
            ExprEllipsisLiteral,
            InterpolatedStringLiteralElement,
        ] => Constant,
    }
    extras {
        PatternArguments => PatternArguments,
        PatternKeyword => PatternKeyword,
        Arguments => CallArguments,
        ParameterWithDefault => ParameterWithDefault,
        Decorator => Decorator,
        ElifElseClause => ElifElseClause,
        TypeParams => TypeParams,
        FString => FStringPart,
        TString => TStringPart,
        StringLiteral => StringPart,
        BytesLiteral => BytesPart,
        Identifier => Identifier,
    }
    extra_groups {
        [StmtIpyEscapeCommand, ExprIpyEscapeCommand] => IpyEscapeCommand,
    }
}

/// Map a Ruff AST node directly to compile-time `KindBits`, preserving async statement forms.
#[inline]
pub(in super::super) fn node_kind_bits(node: AnyNodeRef<'_>, strings: StringContext) -> KindBits {
    if let AnyNodeRef::StmtFunctionDef(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncFunctionDef)) };
    }
    if let AnyNodeRef::StmtFor(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncFor)) };
    }
    if let AnyNodeRef::StmtWith(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncWith)) };
    }
    map_ruff_node_bits(node.kind(), strings)
}
