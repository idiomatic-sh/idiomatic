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
use ryo_parser::{FlatNode, SiblingPosition};
use ryo_parser_haskell::{
    HaskellField, HaskellFlag, HaskellNodeKind, HaskellParseSummary, HaskellParserStorage,
    HaskellTokenKind, HaskellWhitespacePresence,
};

/// Wire wrapper around [`HaskellNodeKind`] converting into this provider's [`Node`].
struct HaskellNodeSchema(HaskellNodeKind);

impl From<HaskellNodeSchema> for Node {
    #[inline]
    fn from(schema: HaskellNodeSchema) -> Self {
        haskell_node_to_node(schema.0)
    }
}

/// Wire wrapper around [`HaskellField`] converting into this provider's [`Field`].
struct HaskellFieldSchema(HaskellField);

impl From<HaskellFieldSchema> for Field {
    #[inline]
    fn from(schema: HaskellFieldSchema) -> Self {
        haskell_field_to_field(schema.0)
    }
}

/// Wire wrapper around [`HaskellTokenKind`] converting into this provider's [`Token`].
struct HaskellTokenSchema(HaskellTokenKind);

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
pub(super) const fn new_storage() -> TsTreeStorage {
    TsTreeStorage {
        parser: HaskellParserStorage::empty(),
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
) -> FlatNode<HaskellNodeKind, HaskellField> {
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

/// Vocabulary `KindBits` for a standalone [`HaskellNodeKind`].
#[inline]
pub(super) fn flat_kind_bits(kind: HaskellNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(Node::from(HaskellNodeSchema(kind))))
}

/// Convert a standalone [`HaskellField`] to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: HaskellField) -> FieldCode {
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

/// Materialize the Ryo [`KindMask`] from a [`HaskellParseSummary`]'s 128-bit token mask.
pub(super) fn build_token_mask(summary: HaskellParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    if summary.whitespace == HaskellWhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut remaining = u128::from(summary.tokens);
    while remaining != 0_u128 {
        let shift = remaining.trailing_zeros();
        if let Ok(idx) = usize::try_from(shift)
            && let Some(&hs_tok) = HaskellTokenKind::ALL.get(idx)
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
pub(super) const fn flat_is_leaf(kind: HaskellNodeKind) -> Flag {
    match kind.is_leaf() {
        HaskellFlag::Yes => Flag::Raised,
        HaskellFlag::No => Flag::Lowered,
    }
}

/// Optional lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
pub(super) fn leaf_token(kind: HaskellNodeKind) -> LeafToken {
    let tok = if kind == HaskellNodeKind::Pragma {
        Token::PragmaLex
    } else if matches!(
        kind,
        HaskellNodeKind::Variable
            | HaskellNodeKind::ImplicitVariable
            | HaskellNodeKind::Label
            | HaskellNodeKind::Name
    ) {
        Token::VariableLex
    } else if kind == HaskellNodeKind::Constructor {
        Token::ConstructorLex
    } else if kind == HaskellNodeKind::Operator {
        Token::OperatorLex
    } else if kind == HaskellNodeKind::ConstructorOperator {
        Token::ConstructorOperatorLex
    } else if kind == HaskellNodeKind::Integer {
        Token::IntegerLex
    } else if kind == HaskellNodeKind::Float {
        Token::FloatLex
    } else if kind == HaskellNodeKind::Char {
        Token::CharLex
    } else if kind == HaskellNodeKind::String {
        Token::StringLex
    } else if kind == HaskellNodeKind::ModuleId {
        Token::ModuleIdLex
    } else if kind == HaskellNodeKind::QuasiquoteBody {
        Token::QuasiquoteBodyLex
    } else {
        return LeafToken::Absent;
    };
    LeafToken::Present(syntax_types::kind_bits(Kind::Token(tok)))
}

/// Half-open UTF-8 byte span of `flat`.
#[inline]
pub(super) fn flat_span(flat: FlatNode<HaskellNodeKind, HaskellField>) -> ByteSpan {
    ByteSpan {
        start: Offset(u32::from(flat.start())),
        end: Offset(u32::from(flat.end())),
    }
}

/// Half-open UTF-8 byte span of `node`.
#[inline]
pub(super) fn node_span(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
) -> ByteSpan {
    flat_span(require_node(nodes, node))
}

/// Borrow the UTF-8 source slice spanned by `flat`.
#[inline]
pub(super) fn flat_text<'ast>(
    flat: FlatNode<HaskellNodeKind, HaskellField>,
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'ast>,
) -> HsText<'ast> {
    flat_text(require_node(nodes, node), source)
}

/// Look up the first direct child of `parent` regardless of field.
#[inline]
pub(super) fn first_child(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    parent: HsNode,
) -> NodeSlot {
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    parent: HsNode,
    field: HaskellField,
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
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
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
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

/// Exhaustive compile-time projection from all 170 [`HaskellNodeKind`] variants to [`Node`].
macro_rules! map_haskell_node_kind {
    ($kind:expr) => {
        match $kind {
            HaskellNodeKind::Haskell => Node::Haskell,
            HaskellNodeKind::Header => Node::Header,
            HaskellNodeKind::Exports => Node::Exports,
            HaskellNodeKind::Export => Node::Export,
            HaskellNodeKind::ModuleExport => Node::ModuleExport,
            HaskellNodeKind::Imports => Node::Imports,
            HaskellNodeKind::Import => Node::Import,
            HaskellNodeKind::ImportList => Node::ImportList,
            HaskellNodeKind::ImportName => Node::ImportName,
            HaskellNodeKind::ImportPackage => Node::ImportPackage,
            HaskellNodeKind::Module => Node::Module,
            HaskellNodeKind::ModuleId => Node::ModuleId,
            HaskellNodeKind::Declarations => Node::Declarations,
            HaskellNodeKind::Function => Node::Function,
            HaskellNodeKind::FunctionHeadParens => Node::FunctionHeadParens,
            HaskellNodeKind::Bind => Node::Bind,
            HaskellNodeKind::Match => Node::Match,
            HaskellNodeKind::Guards => Node::Guards,
            HaskellNodeKind::PatternGuard => Node::PatternGuard,
            HaskellNodeKind::LocalBinds => Node::LocalBinds,
            HaskellNodeKind::Signature => Node::Signature,
            HaskellNodeKind::Fixity => Node::Fixity,
            HaskellNodeKind::DefaultTypes => Node::DefaultTypes,
            HaskellNodeKind::DataType => Node::DataType,
            HaskellNodeKind::DataConstructors => Node::DataConstructors,
            HaskellNodeKind::DataConstructor => Node::DataConstructor,
            HaskellNodeKind::GadtConstructors => Node::GadtConstructors,
            HaskellNodeKind::GadtConstructor => Node::GadtConstructor,
            HaskellNodeKind::Newtype => Node::Newtype,
            HaskellNodeKind::NewtypeConstructor => Node::NewtypeConstructor,
            HaskellNodeKind::TypeSynonym => Node::TypeSynonym,
            HaskellNodeKind::DataFamily => Node::DataFamily,
            HaskellNodeKind::DataInstance => Node::DataInstance,
            HaskellNodeKind::TypeFamily => Node::TypeFamily,
            HaskellNodeKind::TypeInstance => Node::TypeInstance,
            HaskellNodeKind::Equations => Node::Equations,
            HaskellNodeKind::Equation => Node::Equation,
            HaskellNodeKind::TypeFamilyResult => Node::TypeFamilyResult,
            HaskellNodeKind::TypeFamilyInjectivity => Node::TypeFamilyInjectivity,
            HaskellNodeKind::AbstractFamily => Node::AbstractFamily,
            HaskellNodeKind::AssociatedType => Node::AssociatedType,
            HaskellNodeKind::Class => Node::Class,
            HaskellNodeKind::ClassDeclarations => Node::ClassDeclarations,
            HaskellNodeKind::Fundeps => Node::Fundeps,
            HaskellNodeKind::Fundep => Node::Fundep,
            HaskellNodeKind::DefaultSignature => Node::DefaultSignature,
            HaskellNodeKind::Instance => Node::Instance,
            HaskellNodeKind::InstanceDeclarations => Node::InstanceDeclarations,
            HaskellNodeKind::DerivingInstance => Node::DerivingInstance,
            HaskellNodeKind::Deriving => Node::Deriving,
            HaskellNodeKind::DerivingStrategy => Node::DerivingStrategy,
            HaskellNodeKind::Via => Node::Via,
            HaskellNodeKind::PatternSynonym => Node::PatternSynonym,
            HaskellNodeKind::ConstructorSynonyms => Node::ConstructorSynonyms,
            HaskellNodeKind::ConstructorSynonym => Node::ConstructorSynonym,
            HaskellNodeKind::ForeignImport => Node::ForeignImport,
            HaskellNodeKind::ForeignExport => Node::ForeignExport,
            HaskellNodeKind::CallingConvention => Node::CallingConvention,
            HaskellNodeKind::Safety => Node::Safety,
            HaskellNodeKind::Entity => Node::Entity,
            HaskellNodeKind::RoleAnnotation => Node::RoleAnnotation,
            HaskellNodeKind::TypeRole => Node::TypeRole,
            HaskellNodeKind::KindSignature => Node::KindSignature,
            HaskellNodeKind::TopSplice => Node::TopSplice,
            HaskellNodeKind::Pragma => Node::Pragma,
            HaskellNodeKind::Fields => Node::Fields,
            HaskellNodeKind::FieldDecl => Node::FieldDecl,
            HaskellNodeKind::FieldName => Node::FieldName,
            HaskellNodeKind::FieldPath => Node::FieldPath,
            HaskellNodeKind::FieldPattern => Node::FieldPattern,
            HaskellNodeKind::FieldUpdate => Node::FieldUpdate,
            HaskellNodeKind::Record => Node::Record,
            HaskellNodeKind::StrictField => Node::StrictField,
            HaskellNodeKind::LazyField => Node::LazyField,
            HaskellNodeKind::Apply => Node::Apply,
            HaskellNodeKind::Infix => Node::Infix,
            HaskellNodeKind::LeftSection => Node::LeftSection,
            HaskellNodeKind::RightSection => Node::RightSection,
            HaskellNodeKind::Negation => Node::Negation,
            HaskellNodeKind::Lambda => Node::Lambda,
            HaskellNodeKind::LambdaCase => Node::LambdaCase,
            HaskellNodeKind::LambdaCases => Node::LambdaCases,
            HaskellNodeKind::Conditional => Node::Conditional,
            HaskellNodeKind::MultiWayIf => Node::MultiWayIf,
            HaskellNodeKind::Case => Node::Case,
            HaskellNodeKind::Alternatives => Node::Alternatives,
            HaskellNodeKind::Alternative => Node::Alternative,
            HaskellNodeKind::Do => Node::Do,
            HaskellNodeKind::DoModule => Node::DoModule,
            HaskellNodeKind::Rec => Node::Rec,
            HaskellNodeKind::LetIn => Node::LetIn,
            HaskellNodeKind::Let => Node::Let,
            HaskellNodeKind::List => Node::List,
            HaskellNodeKind::EmptyList => Node::EmptyList,
            HaskellNodeKind::ListComprehension => Node::ListComprehension,
            HaskellNodeKind::Qualifiers => Node::Qualifiers,
            HaskellNodeKind::Generator => Node::Generator,
            HaskellNodeKind::Transform => Node::Transform,
            HaskellNodeKind::Group => Node::Group,
            HaskellNodeKind::ArithmeticSequence => Node::ArithmeticSequence,
            HaskellNodeKind::Tuple => Node::Tuple,
            HaskellNodeKind::Unit => Node::Unit,
            HaskellNodeKind::UnboxedTuple => Node::UnboxedTuple,
            HaskellNodeKind::UnboxedUnit => Node::UnboxedUnit,
            HaskellNodeKind::UnboxedSum => Node::UnboxedSum,
            HaskellNodeKind::Parens => Node::Parens,
            HaskellNodeKind::Projection => Node::Projection,
            HaskellNodeKind::ProjectionSelector => Node::ProjectionSelector,
            HaskellNodeKind::Label => Node::Label,
            HaskellNodeKind::TypeApplication => Node::TypeApplication,
            HaskellNodeKind::KindApplication => Node::KindApplication,
            HaskellNodeKind::ExplicitType => Node::ExplicitType,
            HaskellNodeKind::Annotated => Node::Annotated,
            HaskellNodeKind::Context => Node::Context,
            HaskellNodeKind::Forall => Node::Forall,
            HaskellNodeKind::ForallRequired => Node::ForallRequired,
            HaskellNodeKind::QuantifiedVariables => Node::QuantifiedVariables,
            HaskellNodeKind::TypeBinder => Node::TypeBinder,
            HaskellNodeKind::TypeParams => Node::TypeParams,
            HaskellNodeKind::TypePatterns => Node::TypePatterns,
            HaskellNodeKind::LinearFunction => Node::LinearFunction,
            HaskellNodeKind::ImplicitParameter => Node::ImplicitParameter,
            HaskellNodeKind::ImplicitVariable => Node::ImplicitVariable,
            HaskellNodeKind::Promoted => Node::Promoted,
            HaskellNodeKind::Star => Node::Star,
            HaskellNodeKind::Inferred => Node::Inferred,
            HaskellNodeKind::Invisible => Node::Invisible,
            HaskellNodeKind::Patterns => Node::Patterns,
            HaskellNodeKind::AsPattern => Node::AsPattern,
            HaskellNodeKind::Irrefutable => Node::Irrefutable,
            HaskellNodeKind::Strict => Node::Strict,
            HaskellNodeKind::ViewPattern => Node::ViewPattern,
            HaskellNodeKind::Wildcard => Node::Wildcard,
            HaskellNodeKind::Qualified => Node::Qualified,
            HaskellNodeKind::Variable => Node::Variable,
            HaskellNodeKind::Constructor => Node::Constructor,
            HaskellNodeKind::Operator => Node::Operator,
            HaskellNodeKind::ConstructorOperator => Node::ConstructorOperator,
            HaskellNodeKind::Name => Node::Name,
            HaskellNodeKind::Namespace => Node::Namespace,
            HaskellNodeKind::PrefixId => Node::PrefixId,
            HaskellNodeKind::InfixId => Node::InfixId,
            HaskellNodeKind::Prefix => Node::Prefix,
            HaskellNodeKind::PrefixList => Node::PrefixList,
            HaskellNodeKind::PrefixTuple => Node::PrefixTuple,
            HaskellNodeKind::PrefixUnboxedTuple => Node::PrefixUnboxedTuple,
            HaskellNodeKind::PrefixUnboxedSum => Node::PrefixUnboxedSum,
            HaskellNodeKind::Children => Node::Children,
            HaskellNodeKind::AllNames => Node::AllNames,
            HaskellNodeKind::BindingList => Node::BindingList,
            HaskellNodeKind::Literal => Node::Literal,
            HaskellNodeKind::Boolean => Node::Boolean,
            HaskellNodeKind::Integer => Node::Integer,
            HaskellNodeKind::Float => Node::Float,
            HaskellNodeKind::Char => Node::Char,
            HaskellNodeKind::String => Node::String,
            HaskellNodeKind::Splice => Node::Splice,
            HaskellNodeKind::Quote => Node::Quote,
            HaskellNodeKind::TypedQuote => Node::TypedQuote,
            HaskellNodeKind::QuotedExpression => Node::QuotedExpression,
            HaskellNodeKind::QuotedPattern => Node::QuotedPattern,
            HaskellNodeKind::QuotedType => Node::QuotedType,
            HaskellNodeKind::QuotedDecls => Node::QuotedDecls,
            HaskellNodeKind::ThQuotedName => Node::ThQuotedName,
            HaskellNodeKind::Quasiquote => Node::Quasiquote,
            HaskellNodeKind::Quoter => Node::Quoter,
            HaskellNodeKind::QuasiquoteBody => Node::QuasiquoteBody,
            HaskellNodeKind::Special => Node::Special,
            HaskellNodeKind::Modifier => Node::Modifier,
            HaskellNodeKind::Exp => Node::Exp,
        }
    };
}

/// Map a standalone [`HaskellNodeKind`] exhaustively onto this provider's [`Node`] vocabulary.
#[inline]
const fn haskell_node_to_node(kind: HaskellNodeKind) -> Node {
    map_haskell_node_kind!(kind)
}

/// Map a standalone [`HaskellField`] exhaustively onto this provider's [`Field`] vocabulary.
#[inline]
const fn haskell_field_to_field(field: HaskellField) -> Field {
    match field {
        HaskellField::None => Field::None,
        HaskellField::Alias => Field::Alias,
        HaskellField::Alternative => Field::Alternative,
        HaskellField::Alternatives => Field::Alternatives,
        HaskellField::Argument => Field::Argument,
        HaskellField::Arrow => Field::Arrow,
        HaskellField::Associativity => Field::Associativity,
        HaskellField::Bind => Field::Bind,
        HaskellField::Binds => Field::Binds,
        HaskellField::Body => Field::Body,
        HaskellField::CallingConvention => Field::CallingConvention,
        HaskellField::Children => Field::Children,
        HaskellField::Classes => Field::Classes,
        HaskellField::Classifier => Field::Classifier,
        HaskellField::ClosedFamily => Field::ClosedFamily,
        HaskellField::Constraint => Field::Constraint,
        HaskellField::Constructor => Field::Constructor,
        HaskellField::Constructors => Field::Constructors,
        HaskellField::Context => Field::Context,
        HaskellField::Decl => Field::Decl,
        HaskellField::Declaration => Field::Declaration,
        HaskellField::Declarations => Field::Declarations,
        HaskellField::Deriving => Field::Deriving,
        HaskellField::Determined => Field::Determined,
        HaskellField::Element => Field::Element,
        HaskellField::Else => Field::Else,
        HaskellField::Entity => Field::Entity,
        HaskellField::Equation => Field::Equation,
        HaskellField::Export => Field::Export,
        HaskellField::Exports => Field::Exports,
        HaskellField::Expression => Field::Expression,
        HaskellField::RecordSlot => Field::RecordSlot,
        HaskellField::Fields => Field::Fields,
        HaskellField::Forall => Field::Forall,
        HaskellField::From => Field::From,
        HaskellField::Function => Field::Function,
        HaskellField::Fundep => Field::Fundep,
        HaskellField::Fundeps => Field::Fundeps,
        HaskellField::Guard => Field::Guard,
        HaskellField::Guards => Field::Guards,
        HaskellField::Id => Field::Id,
        HaskellField::If => Field::If,
        HaskellField::Implicit => Field::Implicit,
        HaskellField::Import => Field::Import,
        HaskellField::Imports => Field::Imports,
        HaskellField::Key => Field::Key,
        HaskellField::Kind => Field::Kind,
        HaskellField::LeftOperand => Field::LeftOperand,
        HaskellField::Match => Field::Match,
        HaskellField::Matched => Field::Matched,
        HaskellField::Minus => Field::Minus,
        HaskellField::Module => Field::Module,
        HaskellField::Multiplicity => Field::Multiplicity,
        HaskellField::Name => Field::Name,
        HaskellField::Names => Field::Names,
        HaskellField::Namespace => Field::Namespace,
        HaskellField::Number => Field::Number,
        HaskellField::Operator => Field::Operator,
        HaskellField::Package => Field::Package,
        HaskellField::Parameter => Field::Parameter,
        HaskellField::Parens => Field::Parens,
        HaskellField::Pattern => Field::Pattern,
        HaskellField::Patterns => Field::Patterns,
        HaskellField::Precedence => Field::Precedence,
        HaskellField::Qualifier => Field::Qualifier,
        HaskellField::Qualifiers => Field::Qualifiers,
        HaskellField::Quantifier => Field::Quantifier,
        HaskellField::Quoter => Field::Quoter,
        HaskellField::Result => Field::Result,
        HaskellField::RightOperand => Field::RightOperand,
        HaskellField::Role => Field::Role,
        HaskellField::Safety => Field::Safety,
        HaskellField::Signature => Field::Signature,
        HaskellField::Statement => Field::Statement,
        HaskellField::Step => Field::Step,
        HaskellField::Strategy => Field::Strategy,
        HaskellField::Subfield => Field::Subfield,
        HaskellField::Synonym => Field::Synonym,
        HaskellField::Then => Field::Then,
        HaskellField::To => Field::To,
        HaskellField::Transformation => Field::Transformation,
        HaskellField::Type => Field::Type,
        HaskellField::Variable => Field::Variable,
        HaskellField::Variables => Field::Variables,
        HaskellField::Via => Field::Via,
    }
}

/// Map a standalone [`HaskellTokenKind`] exhaustively onto this provider's [`Token`] vocabulary.
#[inline]
pub(super) const fn haskell_token_to_token(tok: HaskellTokenKind) -> Token {
    match tok {
        HaskellTokenKind::Comment => Token::Comment,
        HaskellTokenKind::Haddock => Token::Haddock,
        HaskellTokenKind::Cpp => Token::Cpp,
        HaskellTokenKind::PragmaLex => Token::PragmaLex,
        HaskellTokenKind::VariableLex => Token::VariableLex,
        HaskellTokenKind::ConstructorLex => Token::ConstructorLex,
        HaskellTokenKind::OperatorLex => Token::OperatorLex,
        HaskellTokenKind::ConstructorOperatorLex => Token::ConstructorOperatorLex,
        HaskellTokenKind::IntegerLex => Token::IntegerLex,
        HaskellTokenKind::FloatLex => Token::FloatLex,
        HaskellTokenKind::CharLex => Token::CharLex,
        HaskellTokenKind::StringLex => Token::StringLex,
        HaskellTokenKind::ModuleIdLex => Token::ModuleIdLex,
        HaskellTokenKind::QuasiquoteBodyLex => Token::QuasiquoteBodyLex,
        HaskellTokenKind::KwIf => Token::KwIf,
        HaskellTokenKind::KwThen => Token::KwThen,
        HaskellTokenKind::KwElse => Token::KwElse,
        HaskellTokenKind::KwCase => Token::KwCase,
        HaskellTokenKind::KwCases => Token::KwCases,
        HaskellTokenKind::KwOf => Token::KwOf,
        HaskellTokenKind::KwDo => Token::KwDo,
        HaskellTokenKind::KwMdo => Token::KwMdo,
        HaskellTokenKind::KwRec => Token::KwRec,
        HaskellTokenKind::KwLet => Token::KwLet,
        HaskellTokenKind::KwIn => Token::KwIn,
        HaskellTokenKind::KwWhere => Token::KwWhere,
        HaskellTokenKind::KwModule => Token::KwModule,
        HaskellTokenKind::KwImport => Token::KwImport,
        HaskellTokenKind::KwQualified => Token::KwQualified,
        HaskellTokenKind::KwAs => Token::KwAs,
        HaskellTokenKind::KwHiding => Token::KwHiding,
        HaskellTokenKind::KwData => Token::KwData,
        HaskellTokenKind::KwNewtype => Token::KwNewtype,
        HaskellTokenKind::KwType => Token::KwType,
        HaskellTokenKind::KwFamily => Token::KwFamily,
        HaskellTokenKind::KwClass => Token::KwClass,
        HaskellTokenKind::KwInstance => Token::KwInstance,
        HaskellTokenKind::KwDeriving => Token::KwDeriving,
        HaskellTokenKind::KwVia => Token::KwVia,
        HaskellTokenKind::KwStock => Token::KwStock,
        HaskellTokenKind::KwAnyclass => Token::KwAnyclass,
        HaskellTokenKind::KwDefault => Token::KwDefault,
        HaskellTokenKind::KwInfix => Token::KwInfix,
        HaskellTokenKind::KwInfixl => Token::KwInfixl,
        HaskellTokenKind::KwInfixr => Token::KwInfixr,
        HaskellTokenKind::KwForall => Token::KwForall,
        HaskellTokenKind::KwForeign => Token::KwForeign,
        HaskellTokenKind::KwExport => Token::KwExport,
        HaskellTokenKind::KwPattern => Token::KwPattern,
        HaskellTokenKind::KwRole => Token::KwRole,
        HaskellTokenKind::KwNominal => Token::KwNominal,
        HaskellTokenKind::KwRepresentational => Token::KwRepresentational,
        HaskellTokenKind::KwPhantom => Token::KwPhantom,
        HaskellTokenKind::KwGroup => Token::KwGroup,
        HaskellTokenKind::KwBy => Token::KwBy,
        HaskellTokenKind::KwUsing => Token::KwUsing,
        HaskellTokenKind::LParen => Token::LParen,
        HaskellTokenKind::RParen => Token::RParen,
        HaskellTokenKind::LBracket => Token::LBracket,
        HaskellTokenKind::RBracket => Token::RBracket,
        HaskellTokenKind::LBrace => Token::LBrace,
        HaskellTokenKind::RBrace => Token::RBrace,
        HaskellTokenKind::Comma => Token::Comma,
        HaskellTokenKind::Semicolon => Token::Semicolon,
        HaskellTokenKind::Equals => Token::Equals,
        HaskellTokenKind::Arrow => Token::Arrow,
        HaskellTokenKind::LeftArrow => Token::LeftArrow,
        HaskellTokenKind::FatArrow => Token::FatArrow,
        HaskellTokenKind::DoubleColon => Token::DoubleColon,
        HaskellTokenKind::Pipe => Token::Pipe,
        HaskellTokenKind::Backslash => Token::Backslash,
        HaskellTokenKind::At => Token::At,
        HaskellTokenKind::Tilde => Token::Tilde,
        HaskellTokenKind::Bang => Token::Bang,
        HaskellTokenKind::Dot => Token::Dot,
        HaskellTokenKind::DotDot => Token::DotDot,
        HaskellTokenKind::Backtick => Token::Backtick,
        HaskellTokenKind::Underscore => Token::Underscore,
        HaskellTokenKind::Minus => Token::Minus,
        HaskellTokenKind::Dollar => Token::Dollar,
        HaskellTokenKind::PunctLex => Token::PunctLex,
        HaskellTokenKind::ErrorLex => Token::ErrorLex,
    }
}

/// Map a standalone [`HaskellNodeKind`] variant to its kebab-case static name for canonical keys.
#[inline]
pub(super) fn node_kebab_name(kind: HaskellNodeKind) -> FieldNameText {
    FieldNameText(Node::from(HaskellNodeSchema(kind)).into())
}

/// Map a standalone [`HaskellField`] to its kebab-case static field name (or empty for `HaskellField::None`).
#[inline]
pub(super) fn field_kebab_name(field: HaskellField) -> FieldNameText {
    if field == HaskellField::None {
        return FieldNameText(EMPTY_TEXT);
    }
    FieldNameText(Field::from(HaskellFieldSchema(field)).into())
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
