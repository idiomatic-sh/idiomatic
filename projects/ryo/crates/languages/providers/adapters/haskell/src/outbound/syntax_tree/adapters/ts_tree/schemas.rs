//! Pure flat-node helpers, vocabulary projections, operator projection, bounded storage, and comments.

use super::constants::EMPTY_TEXT;
use super::types::{
    FieldNameText, HsNode, HsText, LeafToken, NodeSlot, SingleMatch, SourceText, TsTreeStorage,
};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, KindMask, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_haskell::{
    Field as ParserField, LexFlag, NodeKind, ParseSummary, Storage, Token as ParserToken,
    WhitespacePresence,
};

/// Wire wrapper around [`NodeKind`] converting into this provider's [`Node`].
struct HaskellNodeSchema(NodeKind);

impl From<HaskellNodeSchema> for Node {
    #[inline]
    fn from(schema: HaskellNodeSchema) -> Self {
        haskell_node_to_node(schema.0)
    }
}

/// Wire wrapper around [`Field`] converting into this provider's [`Field`].
struct HaskellFieldSchema(ParserField);

impl From<HaskellFieldSchema> for Field {
    #[inline]
    fn from(schema: HaskellFieldSchema) -> Self {
        haskell_field_to_field(schema.0)
    }
}

/// Wire wrapper around [`Token`] converting into this provider's [`Token`].
struct HaskellTokenSchema(ParserToken);

impl From<HaskellTokenSchema> for Token {
    #[inline]
    fn from(schema: HaskellTokenSchema) -> Self {
        haskell_token_to_token(schema.0)
    }
}

/// Convert a `u32` index or byte offset into `usize` without lossy fallbacks or `as`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "Haskell u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Construct empty worker-local scratch storage with zero initial heap allocations.
pub(super) fn new_storage() -> TsTreeStorage {
    TsTreeStorage {
        parser: Storage::empty(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Downgrade a populated worker-local comments buffer to an immutable `'ast` slice.
#[inline]
pub(super) fn freeze_comments(buf: &mut Vec<RawComment>) -> &[RawComment] {
    buf.as_slice()
}

/// Checked conversion from `usize` byte length or node index into `u32`, failing loudly on overflow.
#[inline]
pub(super) fn try_usize_to_u32(value: usize) -> Result<u32, WalkError> {
    match u32::try_from(value) {
        Ok(narrow) => Ok(narrow),
        Err(_) => Err(WalkError::Library),
    }
}

/// Look up a validated flat node by `HsNode`, failing loudly if corrupted/out-of-bounds.
#[inline]
pub(super) fn require_node(
    nodes: &[FlatNode<NodeKind, ParserField>],
    node: HsNode,
) -> FlatNode<NodeKind, ParserField> {
    let idx = u32_to_usize(node.0);
    if let Some(&flat) = nodes.get(idx) {
        return flat;
    }
    assert!(
        idx < nodes.len(),
        "invalid HsNode({idx}) outside validated arena length {}",
        nodes.len()
    );
    std::process::abort()
}

/// Vocabulary `KindBits` for a standalone [`NodeKind`].
#[inline]
pub(super) fn flat_kind_bits(kind: NodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(Node::from(HaskellNodeSchema(kind))))
}

/// Convert a standalone [`Field`] to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: ParserField) -> FieldCode {
    FieldCode::from(Field::from(HaskellFieldSchema(field)))
}

/// Map a [`SiblingPosition`] directly to [`SiblingEdges`].
#[inline]
pub(super) const fn sibling_edges_of(pos: SiblingPosition) -> SiblingEdges {
    match pos {
        SiblingPosition::Only => SiblingEdges::Neither,
        SiblingPosition::First => SiblingEdges::NoPrev,
        SiblingPosition::Middle => SiblingEdges::Both,
        SiblingPosition::Last => SiblingEdges::NoNext,
    }
}

/// Materialize the Ryo [`KindMask`] from a [`ParseSummary`]'s 128-bit token mask.
pub(super) fn build_token_mask(summary: ParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    if summary.whitespace == WhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut remaining = u128::from(summary.tokens);
    while remaining != 0_u128 {
        let shift = remaining.trailing_zeros();
        if let Ok(idx) = usize::try_from(shift)
            && let Some(&hs_tok) = ParserToken::ALL.get(idx)
        {
            mask.extend([syntax_types::kind_bits(Kind::Token(Token::from(
                HaskellTokenSchema(hs_tok),
            )))]);
        }
        remaining &= remaining - 1_u128;
    }
    mask
}

/// Whether `kind` is guaranteed to have zero child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: NodeKind) -> Flag {
    match kind.is_leaf() {
        LexFlag::Yes => Flag::Raised,
        LexFlag::No => Flag::Lowered,
    }
}

/// Optional lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
pub(super) fn leaf_token(kind: NodeKind) -> LeafToken {
    let tok = if kind == NodeKind::Pragma {
        Token::PragmaLex
    } else if matches!(
        kind,
        NodeKind::Variable | NodeKind::ImplicitVariable | NodeKind::Label | NodeKind::Name
    ) {
        Token::VariableLex
    } else if kind == NodeKind::Constructor {
        Token::ConstructorLex
    } else if kind == NodeKind::Operator {
        Token::OperatorLex
    } else if kind == NodeKind::ConstructorOperator {
        Token::ConstructorOperatorLex
    } else if kind == NodeKind::Integer {
        Token::IntegerLex
    } else if kind == NodeKind::Float {
        Token::FloatLex
    } else if kind == NodeKind::Char {
        Token::CharLex
    } else if kind == NodeKind::String {
        Token::StringLex
    } else if kind == NodeKind::ModuleId {
        Token::ModuleIdLex
    } else if kind == NodeKind::QuasiquoteBody {
        Token::QuasiquoteBodyLex
    } else {
        return LeafToken::Absent;
    };
    LeafToken::Present(syntax_types::kind_bits(Kind::Token(tok)))
}

/// Half-open UTF-8 byte span of `flat`.
#[inline]
pub(super) fn flat_span(flat: FlatNode<NodeKind, ParserField>) -> ByteSpan {
    ByteSpan {
        start: Offset(u32::from(flat.start())),
        end: Offset(u32::from(flat.end())),
    }
}

/// Half-open UTF-8 byte span of `node`.
#[inline]
pub(super) fn node_span(nodes: &[FlatNode<NodeKind, ParserField>], node: HsNode) -> ByteSpan {
    flat_span(require_node(nodes, node))
}

/// Borrow the UTF-8 source slice spanned by `flat`.
#[inline]
pub(super) fn flat_text<'ast>(
    flat: FlatNode<NodeKind, ParserField>,
    source: SourceText<'ast>,
) -> HsText<'ast> {
    if let Some(slice) = source
        .0
        .get(u32_to_usize(u32::from(flat.start()))..u32_to_usize(u32::from(flat.end())))
    {
        HsText(slice)
    } else {
        HsText(EMPTY_TEXT)
    }
}

/// Borrow the UTF-8 source slice spanned by `node`.
#[inline]
pub(super) fn node_text<'ast>(
    nodes: &[FlatNode<NodeKind, ParserField>],
    node: HsNode,
    source: SourceText<'ast>,
) -> HsText<'ast> {
    flat_text(require_node(nodes, node), source)
}

/// Look up the first direct child of `parent` regardless of field.
#[inline]
pub(super) fn first_child(nodes: &[FlatNode<NodeKind, ParserField>], parent: HsNode) -> NodeSlot {
    let pflat = require_node(nodes, parent);
    let child_idx = parent.0.saturating_add(1_u32);
    if child_idx < u32::from(pflat.subtree_end()) {
        NodeSlot::Present(HsNode(child_idx))
    } else {
        NodeSlot::Absent
    }
}

/// Look up the first direct child of `parent` carrying typed `field`.
#[inline]
pub(super) fn child_by_field(
    nodes: &[FlatNode<NodeKind, ParserField>],
    parent: HsNode,
    field: ParserField,
) -> NodeSlot {
    let pflat = require_node(nodes, parent);
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.field() == field {
            return NodeSlot::Present(HsNode(idx));
        }
        idx = u32::from(cflat.subtree_end());
    }
    NodeSlot::Absent
}

/// Push all direct AST children of `parent` into `out` in O(children).
#[inline]
pub(super) fn push_children(
    nodes: &[FlatNode<NodeKind, ParserField>],
    parent: HsNode,
    out: &mut Vec<HsNode>,
) {
    let pflat = require_node(nodes, parent);
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        out.push(HsNode(idx));
        idx = u32::from(cflat.subtree_end());
    }
}

/// Push all direct AST children of `parent` matching `field` into `out`.
#[inline]
pub(super) fn push_field_children(
    nodes: &[FlatNode<NodeKind, ParserField>],
    parent: HsNode,
    field: FieldCode,
    out: &mut Vec<HsNode>,
) {
    let pflat = require_node(nodes, parent);
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if flat_field_code(cflat.field()) == field {
            out.push(HsNode(idx));
        }
        idx = u32::from(cflat.subtree_end());
    }
}

/// Find the unique direct child of `parent` matching `field`.
#[inline]
pub(super) fn find_field_child(
    nodes: &[FlatNode<NodeKind, ParserField>],
    parent: HsNode,
    field: FieldCode,
) -> FieldChild<HsNode> {
    let pflat = require_node(nodes, parent);
    let end = u32::from(pflat.subtree_end());
    let mut found = SingleMatch::Absent;
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if flat_field_code(cflat.field()) == field {
            match found {
                SingleMatch::Absent => found = SingleMatch::Single(HsNode(idx)),
                SingleMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        idx = u32::from(cflat.subtree_end());
    }
    match found {
        SingleMatch::Absent => FieldChild::Absent,
        SingleMatch::Single(node) => FieldChild::Single(node),
    }
}

/// Exhaustive compile-time projection from all 170 [`NodeKind`] variants to [`Node`].
macro_rules! map_haskell_node_kind {
    ($kind:expr) => {
        match $kind {
            NodeKind::Haskell => Node::Haskell,
            NodeKind::Header => Node::Header,
            NodeKind::Exports => Node::Exports,
            NodeKind::Export => Node::Export,
            NodeKind::ModuleExport => Node::ModuleExport,
            NodeKind::Imports => Node::Imports,
            NodeKind::Import => Node::Import,
            NodeKind::ImportList => Node::ImportList,
            NodeKind::ImportName => Node::ImportName,
            NodeKind::ImportPackage => Node::ImportPackage,
            NodeKind::Module => Node::Module,
            NodeKind::ModuleId => Node::ModuleId,
            NodeKind::Declarations => Node::Declarations,
            NodeKind::Function => Node::Function,
            NodeKind::FunctionHeadParens => Node::FunctionHeadParens,
            NodeKind::Bind => Node::Bind,
            NodeKind::Match => Node::Match,
            NodeKind::Guards => Node::Guards,
            NodeKind::PatternGuard => Node::PatternGuard,
            NodeKind::LocalBinds => Node::LocalBinds,
            NodeKind::Signature => Node::Signature,
            NodeKind::Fixity => Node::Fixity,
            NodeKind::DefaultTypes => Node::DefaultTypes,
            NodeKind::DataType => Node::DataType,
            NodeKind::DataConstructors => Node::DataConstructors,
            NodeKind::DataConstructor => Node::DataConstructor,
            NodeKind::GadtConstructors => Node::GadtConstructors,
            NodeKind::GadtConstructor => Node::GadtConstructor,
            NodeKind::Newtype => Node::Newtype,
            NodeKind::NewtypeConstructor => Node::NewtypeConstructor,
            NodeKind::TypeSynonym => Node::TypeSynonym,
            NodeKind::DataFamily => Node::DataFamily,
            NodeKind::DataInstance => Node::DataInstance,
            NodeKind::TypeFamily => Node::TypeFamily,
            NodeKind::TypeInstance => Node::TypeInstance,
            NodeKind::Equations => Node::Equations,
            NodeKind::Equation => Node::Equation,
            NodeKind::TypeFamilyResult => Node::TypeFamilyResult,
            NodeKind::TypeFamilyInjectivity => Node::TypeFamilyInjectivity,
            NodeKind::AbstractFamily => Node::AbstractFamily,
            NodeKind::AssociatedType => Node::AssociatedType,
            NodeKind::Class => Node::Class,
            NodeKind::ClassDeclarations => Node::ClassDeclarations,
            NodeKind::Fundeps => Node::Fundeps,
            NodeKind::Fundep => Node::Fundep,
            NodeKind::DefaultSignature => Node::DefaultSignature,
            NodeKind::Instance => Node::Instance,
            NodeKind::InstanceDeclarations => Node::InstanceDeclarations,
            NodeKind::DerivingInstance => Node::DerivingInstance,
            NodeKind::Deriving => Node::Deriving,
            NodeKind::DerivingStrategy => Node::DerivingStrategy,
            NodeKind::Via => Node::Via,
            NodeKind::PatternSynonym => Node::PatternSynonym,
            NodeKind::ConstructorSynonyms => Node::ConstructorSynonyms,
            NodeKind::ConstructorSynonym => Node::ConstructorSynonym,
            NodeKind::ForeignImport => Node::ForeignImport,
            NodeKind::ForeignExport => Node::ForeignExport,
            NodeKind::CallingConvention => Node::CallingConvention,
            NodeKind::Safety => Node::Safety,
            NodeKind::Entity => Node::Entity,
            NodeKind::RoleAnnotation => Node::RoleAnnotation,
            NodeKind::TypeRole => Node::TypeRole,
            NodeKind::KindSignature => Node::KindSignature,
            NodeKind::TopSplice => Node::TopSplice,
            NodeKind::Pragma => Node::Pragma,
            NodeKind::Fields => Node::Fields,
            NodeKind::FieldDecl => Node::FieldDecl,
            NodeKind::FieldName => Node::FieldName,
            NodeKind::FieldPath => Node::FieldPath,
            NodeKind::FieldPattern => Node::FieldPattern,
            NodeKind::FieldUpdate => Node::FieldUpdate,
            NodeKind::Record => Node::Record,
            NodeKind::StrictField => Node::StrictField,
            NodeKind::LazyField => Node::LazyField,
            NodeKind::Apply => Node::Apply,
            NodeKind::Infix => Node::Infix,
            NodeKind::LeftSection => Node::LeftSection,
            NodeKind::RightSection => Node::RightSection,
            NodeKind::Negation => Node::Negation,
            NodeKind::Lambda => Node::Lambda,
            NodeKind::LambdaCase => Node::LambdaCase,
            NodeKind::LambdaCases => Node::LambdaCases,
            NodeKind::Conditional => Node::Conditional,
            NodeKind::MultiWayIf => Node::MultiWayIf,
            NodeKind::Case => Node::Case,
            NodeKind::Alternatives => Node::Alternatives,
            NodeKind::Alternative => Node::Alternative,
            NodeKind::Do => Node::Do,
            NodeKind::DoModule => Node::DoModule,
            NodeKind::Rec => Node::Rec,
            NodeKind::LetIn => Node::LetIn,
            NodeKind::Let => Node::Let,
            NodeKind::List => Node::List,
            NodeKind::EmptyList => Node::EmptyList,
            NodeKind::ListComprehension => Node::ListComprehension,
            NodeKind::Qualifiers => Node::Qualifiers,
            NodeKind::Generator => Node::Generator,
            NodeKind::Transform => Node::Transform,
            NodeKind::Group => Node::Group,
            NodeKind::ArithmeticSequence => Node::ArithmeticSequence,
            NodeKind::Tuple => Node::Tuple,
            NodeKind::Unit => Node::Unit,
            NodeKind::UnboxedTuple => Node::UnboxedTuple,
            NodeKind::UnboxedUnit => Node::UnboxedUnit,
            NodeKind::UnboxedSum => Node::UnboxedSum,
            NodeKind::Parens => Node::Parens,
            NodeKind::Projection => Node::Projection,
            NodeKind::ProjectionSelector => Node::ProjectionSelector,
            NodeKind::Label => Node::Label,
            NodeKind::TypeApplication => Node::TypeApplication,
            NodeKind::KindApplication => Node::KindApplication,
            NodeKind::ExplicitType => Node::ExplicitType,
            NodeKind::Annotated => Node::Annotated,
            NodeKind::Context => Node::Context,
            NodeKind::Forall => Node::Forall,
            NodeKind::ForallRequired => Node::ForallRequired,
            NodeKind::QuantifiedVariables => Node::QuantifiedVariables,
            NodeKind::TypeBinder => Node::TypeBinder,
            NodeKind::TypeParams => Node::TypeParams,
            NodeKind::TypePatterns => Node::TypePatterns,
            NodeKind::LinearFunction => Node::LinearFunction,
            NodeKind::ImplicitParameter => Node::ImplicitParameter,
            NodeKind::ImplicitVariable => Node::ImplicitVariable,
            NodeKind::Promoted => Node::Promoted,
            NodeKind::Star => Node::Star,
            NodeKind::Inferred => Node::Inferred,
            NodeKind::Invisible => Node::Invisible,
            NodeKind::Patterns => Node::Patterns,
            NodeKind::AsPattern => Node::AsPattern,
            NodeKind::Irrefutable => Node::Irrefutable,
            NodeKind::Strict => Node::Strict,
            NodeKind::ViewPattern => Node::ViewPattern,
            NodeKind::Wildcard => Node::Wildcard,
            NodeKind::Qualified => Node::Qualified,
            NodeKind::Variable => Node::Variable,
            NodeKind::Constructor => Node::Constructor,
            NodeKind::Operator => Node::Operator,
            NodeKind::ConstructorOperator => Node::ConstructorOperator,
            NodeKind::Name => Node::Name,
            NodeKind::Namespace => Node::Namespace,
            NodeKind::PrefixId => Node::PrefixId,
            NodeKind::InfixId => Node::InfixId,
            NodeKind::Prefix => Node::Prefix,
            NodeKind::PrefixList => Node::PrefixList,
            NodeKind::PrefixTuple => Node::PrefixTuple,
            NodeKind::PrefixUnboxedTuple => Node::PrefixUnboxedTuple,
            NodeKind::PrefixUnboxedSum => Node::PrefixUnboxedSum,
            NodeKind::Children => Node::Children,
            NodeKind::AllNames => Node::AllNames,
            NodeKind::BindingList => Node::BindingList,
            NodeKind::Literal => Node::Literal,
            NodeKind::Boolean => Node::Boolean,
            NodeKind::Integer => Node::Integer,
            NodeKind::Float => Node::Float,
            NodeKind::Char => Node::Char,
            NodeKind::String => Node::String,
            NodeKind::Splice => Node::Splice,
            NodeKind::Quote => Node::Quote,
            NodeKind::TypedQuote => Node::TypedQuote,
            NodeKind::QuotedExpression => Node::QuotedExpression,
            NodeKind::QuotedPattern => Node::QuotedPattern,
            NodeKind::QuotedType => Node::QuotedType,
            NodeKind::QuotedDecls => Node::QuotedDecls,
            NodeKind::ThQuotedName => Node::ThQuotedName,
            NodeKind::Quasiquote => Node::Quasiquote,
            NodeKind::Quoter => Node::Quoter,
            NodeKind::QuasiquoteBody => Node::QuasiquoteBody,
            NodeKind::Special => Node::Special,
            NodeKind::Modifier => Node::Modifier,
            NodeKind::Exp => Node::Exp,
        }
    };
}

/// Map a standalone [`NodeKind`] exhaustively onto this provider's [`Node`] vocabulary.
#[inline]
const fn haskell_node_to_node(kind: NodeKind) -> Node {
    map_haskell_node_kind!(kind)
}

/// Map a standalone [`Field`] exhaustively onto this provider's [`Field`] vocabulary.
#[inline]
const fn haskell_field_to_field(field: ParserField) -> Field {
    match field {
        ParserField::None => Field::None,
        ParserField::Alias => Field::Alias,
        ParserField::Alternative => Field::Alternative,
        ParserField::Alternatives => Field::Alternatives,
        ParserField::Argument => Field::Argument,
        ParserField::Arrow => Field::Arrow,
        ParserField::Associativity => Field::Associativity,
        ParserField::Bind => Field::Bind,
        ParserField::Binds => Field::Binds,
        ParserField::Body => Field::Body,
        ParserField::CallingConvention => Field::CallingConvention,
        ParserField::Children => Field::Children,
        ParserField::Classes => Field::Classes,
        ParserField::Classifier => Field::Classifier,
        ParserField::ClosedFamily => Field::ClosedFamily,
        ParserField::Constraint => Field::Constraint,
        ParserField::Constructor => Field::Constructor,
        ParserField::Constructors => Field::Constructors,
        ParserField::Context => Field::Context,
        ParserField::Decl => Field::Decl,
        ParserField::Declaration => Field::Declaration,
        ParserField::Declarations => Field::Declarations,
        ParserField::Deriving => Field::Deriving,
        ParserField::Determined => Field::Determined,
        ParserField::Element => Field::Element,
        ParserField::Else => Field::Else,
        ParserField::Entity => Field::Entity,
        ParserField::Equation => Field::Equation,
        ParserField::Export => Field::Export,
        ParserField::Exports => Field::Exports,
        ParserField::Expression => Field::Expression,
        ParserField::RecordSlot => Field::RecordSlot,
        ParserField::Fields => Field::Fields,
        ParserField::Forall => Field::Forall,
        ParserField::From => Field::From,
        ParserField::Function => Field::Function,
        ParserField::Fundep => Field::Fundep,
        ParserField::Fundeps => Field::Fundeps,
        ParserField::Guard => Field::Guard,
        ParserField::Guards => Field::Guards,
        ParserField::Id => Field::Id,
        ParserField::If => Field::If,
        ParserField::Implicit => Field::Implicit,
        ParserField::Import => Field::Import,
        ParserField::Imports => Field::Imports,
        ParserField::Key => Field::Key,
        ParserField::Kind => Field::Kind,
        ParserField::LeftOperand => Field::LeftOperand,
        ParserField::Match => Field::Match,
        ParserField::Matched => Field::Matched,
        ParserField::Minus => Field::Minus,
        ParserField::Module => Field::Module,
        ParserField::Multiplicity => Field::Multiplicity,
        ParserField::Name => Field::Name,
        ParserField::Names => Field::Names,
        ParserField::Namespace => Field::Namespace,
        ParserField::Number => Field::Number,
        ParserField::Operator => Field::Operator,
        ParserField::Package => Field::Package,
        ParserField::Parameter => Field::Parameter,
        ParserField::Parens => Field::Parens,
        ParserField::Pattern => Field::Pattern,
        ParserField::Patterns => Field::Patterns,
        ParserField::Precedence => Field::Precedence,
        ParserField::Qualifier => Field::Qualifier,
        ParserField::Qualifiers => Field::Qualifiers,
        ParserField::Quantifier => Field::Quantifier,
        ParserField::Quoter => Field::Quoter,
        ParserField::Result => Field::Result,
        ParserField::RightOperand => Field::RightOperand,
        ParserField::Role => Field::Role,
        ParserField::Safety => Field::Safety,
        ParserField::Signature => Field::Signature,
        ParserField::Statement => Field::Statement,
        ParserField::Step => Field::Step,
        ParserField::Strategy => Field::Strategy,
        ParserField::Subfield => Field::Subfield,
        ParserField::Synonym => Field::Synonym,
        ParserField::Then => Field::Then,
        ParserField::To => Field::To,
        ParserField::Transformation => Field::Transformation,
        ParserField::Type => Field::Type,
        ParserField::Variable => Field::Variable,
        ParserField::Variables => Field::Variables,
        ParserField::Via => Field::Via,
    }
}

/// Map a standalone [`Token`] exhaustively onto this provider's [`Token`] vocabulary.
#[inline]
pub(super) const fn haskell_token_to_token(tok: ParserToken) -> Token {
    match tok {
        ParserToken::Comment => Token::Comment,
        ParserToken::Haddock => Token::Haddock,
        ParserToken::Cpp => Token::Cpp,
        ParserToken::PragmaLex => Token::PragmaLex,
        ParserToken::VariableLex => Token::VariableLex,
        ParserToken::ConstructorLex => Token::ConstructorLex,
        ParserToken::OperatorLex => Token::OperatorLex,
        ParserToken::ConstructorOperatorLex => Token::ConstructorOperatorLex,
        ParserToken::IntegerLex => Token::IntegerLex,
        ParserToken::FloatLex => Token::FloatLex,
        ParserToken::CharLex => Token::CharLex,
        ParserToken::StringLex => Token::StringLex,
        ParserToken::ModuleIdLex => Token::ModuleIdLex,
        ParserToken::QuasiquoteBodyLex => Token::QuasiquoteBodyLex,
        ParserToken::KwIf => Token::KwIf,
        ParserToken::KwThen => Token::KwThen,
        ParserToken::KwElse => Token::KwElse,
        ParserToken::KwCase => Token::KwCase,
        ParserToken::KwCases => Token::KwCases,
        ParserToken::KwOf => Token::KwOf,
        ParserToken::KwDo => Token::KwDo,
        ParserToken::KwMdo => Token::KwMdo,
        ParserToken::KwRec => Token::KwRec,
        ParserToken::KwLet => Token::KwLet,
        ParserToken::KwIn => Token::KwIn,
        ParserToken::KwWhere => Token::KwWhere,
        ParserToken::KwModule => Token::KwModule,
        ParserToken::KwImport => Token::KwImport,
        ParserToken::KwQualified => Token::KwQualified,
        ParserToken::KwAs => Token::KwAs,
        ParserToken::KwHiding => Token::KwHiding,
        ParserToken::KwData => Token::KwData,
        ParserToken::KwNewtype => Token::KwNewtype,
        ParserToken::KwType => Token::KwType,
        ParserToken::KwFamily => Token::KwFamily,
        ParserToken::KwClass => Token::KwClass,
        ParserToken::KwInstance => Token::KwInstance,
        ParserToken::KwDeriving => Token::KwDeriving,
        ParserToken::KwVia => Token::KwVia,
        ParserToken::KwStock => Token::KwStock,
        ParserToken::KwAnyclass => Token::KwAnyclass,
        ParserToken::KwDefault => Token::KwDefault,
        ParserToken::KwInfix => Token::KwInfix,
        ParserToken::KwInfixl => Token::KwInfixl,
        ParserToken::KwInfixr => Token::KwInfixr,
        ParserToken::KwForall => Token::KwForall,
        ParserToken::KwForeign => Token::KwForeign,
        ParserToken::KwExport => Token::KwExport,
        ParserToken::KwPattern => Token::KwPattern,
        ParserToken::KwRole => Token::KwRole,
        ParserToken::KwNominal => Token::KwNominal,
        ParserToken::KwRepresentational => Token::KwRepresentational,
        ParserToken::KwPhantom => Token::KwPhantom,
        ParserToken::KwGroup => Token::KwGroup,
        ParserToken::KwBy => Token::KwBy,
        ParserToken::KwUsing => Token::KwUsing,
        ParserToken::LParen => Token::LParen,
        ParserToken::RParen => Token::RParen,
        ParserToken::LBracket => Token::LBracket,
        ParserToken::RBracket => Token::RBracket,
        ParserToken::LBrace => Token::LBrace,
        ParserToken::RBrace => Token::RBrace,
        ParserToken::Comma => Token::Comma,
        ParserToken::Semicolon => Token::Semicolon,
        ParserToken::Equals => Token::Equals,
        ParserToken::Arrow => Token::Arrow,
        ParserToken::LeftArrow => Token::LeftArrow,
        ParserToken::FatArrow => Token::FatArrow,
        ParserToken::DoubleColon => Token::DoubleColon,
        ParserToken::Pipe => Token::Pipe,
        ParserToken::Backslash => Token::Backslash,
        ParserToken::At => Token::At,
        ParserToken::Tilde => Token::Tilde,
        ParserToken::Bang => Token::Bang,
        ParserToken::Dot => Token::Dot,
        ParserToken::DotDot => Token::DotDot,
        ParserToken::Backtick => Token::Backtick,
        ParserToken::Underscore => Token::Underscore,
        ParserToken::Minus => Token::Minus,
        ParserToken::Dollar => Token::Dollar,
        ParserToken::PunctLex => Token::PunctLex,
        ParserToken::ErrorLex => Token::ErrorLex,
    }
}

/// Map a standalone [`NodeKind`] variant to its kebab-case static name for canonical keys.
#[inline]
pub(super) fn node_kebab_name(kind: NodeKind) -> FieldNameText {
    FieldNameText(Node::from(HaskellNodeSchema(kind)).into())
}

/// Map a standalone [`Field`] to its kebab-case static field name (or empty for `Field::None`).
#[inline]
pub(super) fn field_kebab_name(field: ParserField) -> FieldNameText {
    if field == ParserField::None {
        return FieldNameText(EMPTY_TEXT);
    }
    FieldNameText(Field::from(HaskellFieldSchema(field)).into())
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
