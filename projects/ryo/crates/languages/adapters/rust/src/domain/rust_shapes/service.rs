//! Implementation of `RustShapes`: direct `FileTree`-backed bottom-up expression-shape equivalence
//! classes without hydrating `Elements` or `Symbols`, releasing oversized scratch immediately.

use super::interface::RustShapes;
use super::types::{KeyCompleteness, TreeShapeInput};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::ShapeTable;
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::service::{is_token_bit, kind_bits, kind_of};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, ByteSpan, Cells as _, CellsService, Count, Dictionary, ExpressionShapeRow, Flag,
    Intern as _, KeyWordPush, Keys as _, KeysService, Missing, NO_FIELD, NO_SYMBOL, NameText,
    Position, PropertyId, PropertyText, ReportText, Rows, ShapeWord, Symbol, TextBytes, TreeImpact,
    TreeRead as _, TreeText as _,
};

/// Stateless service implementing `RustShapes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RustShapesService;

impl RustShapes for RustShapesService {
    fn fill_tree(
        &self,
        input: TreeShapeInput<'_>,
        shapes: &mut ShapeTable,
        words: &mut Dictionary,
        rows: &mut impl Rows<ExpressionShapeRow>,
    ) {
        let total = u32::try_from(usize::from(input.tree.element_count())).unwrap_or(u32::MAX);
        let own_end = input
            .tree
            .embedded_segments()
            .next()
            .map_or(total, |seg| u32::from(seg.root));
        let root_kind = kind_bits(Kind::Node(Node::SourceFile));
        let mut root_count = 0_usize;
        let mut single_root = None;
        for raw in 0_u32..own_end {
            let pos = Position::from(raw);
            if is_token_bit(input.token_bits, pos) == Leaf::Node
                && input.tree.kind_of(pos) == root_kind
            {
                if single_root.is_none() {
                    single_root = Some(pos);
                }
                root_count = root_count.saturating_add(1_usize);
            }
        }
        let Some(first_root) = single_root else {
            return;
        };
        if input
            .tree
            .diagnostics()
            .any(|diag| diag.metadata.impact != TreeImpact::Preserved)
        {
            for _ in 0_usize..root_count {
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
            }
            return;
        }
        let own_count = Count::from(usize::try_from(own_end).unwrap_or(usize::MAX));
        if compute_tree_shapes(input, own_count, shapes, words) == KeyCompleteness::Partial {
            ModelService.release_shapes(shapes);
            for _ in 0_usize..root_count {
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
            }
            return;
        }
        if root_count == 1_usize {
            emit_rows_for_root(input, first_root, shapes, rows);
        } else {
            for raw in 0_u32..own_end {
                let pos = Position::from(raw);
                if is_token_bit(input.token_bits, pos) == Leaf::Node
                    && input.tree.kind_of(pos) == root_kind
                {
                    emit_rows_for_root(input, pos, shapes, rows);
                }
            }
        }
        ModelService.release_shapes(shapes);
    }
}

/// Interns a UTF-8 `ByteSlice` into the per-file `Dictionary`, returning `NO_SYMBOL` for invalid UTF-8.
fn intern_bytes(words: &mut Dictionary, bytes: ByteSlice<'_>) -> Symbol {
    let raw: &[u8] = bytes.into();
    if std::str::from_utf8(raw).is_ok() {
        Symbol::from(u32::from(words.intern(TextBytes::from(raw))))
    } else {
        NO_SYMBOL
    }
}

/// Interns a borrowed `NameText` into the per-file `Dictionary`.
fn intern_text(words: &mut Dictionary, text: NameText<'_>) -> Symbol {
    Symbol::from(u32::from(
        words.intern(TextBytes::from(<&str>::from(text).as_bytes())),
    ))
}

/// Interns the raw source bytes covered by `span` into `words`, or `NO_SYMBOL` when out-of-bounds or invalid UTF-8.
fn intern_span(words: &mut Dictionary, source: ByteSlice<'_>, span: ByteSpan) -> Symbol {
    let raw: &[u8] = source.into();
    let from = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
    let to = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
    raw.get(from..to).map_or(NO_SYMBOL, |slice| {
        intern_bytes(words, ByteSlice::from(slice))
    })
}

/// Returns the single node child of a parenthesized expression, pattern, or type.
fn parenthesized_child(
    input: TreeShapeInput<'_>,
    at: Position,
    node_kind: Kind,
) -> Option<Position> {
    if !matches!(
        node_kind,
        Kind::Node(Node::ParenExpr | Node::ParenPat | Node::ParenType)
    ) {
        return None;
    }
    let mut held = input
        .tree
        .children_of(at)
        .iter()
        .copied()
        .filter(|child| is_token_bit(input.token_bits, *child) == Leaf::Node);
    match (held.next(), held.next()) {
        (Some(only), None) => Some(only),
        (Some(_), Some(_)) | (None, _) => None,
    }
}

/// Builds the structural key word for one token child directly from `FileTree` and `source`.
fn token_shape_word(
    input: TreeShapeInput<'_>,
    child: Position,
    has_numeric: Flag,
    words: &mut Dictionary,
) -> Option<ShapeWord> {
    let bits = input.tree.kind_of(child);
    match kind_of(bits) {
        Kind::Token(Token::Whitespace | Token::Newline | Token::Comment)
        | Kind::Extra(_)
        | Kind::Node(_) => None,
        Kind::Token(Token::IntNumber | Token::FloatNumber) if has_numeric == Flag::Raised => None,
        Kind::Token(Token::String) => {
            let text = match input.tree.property_of(child, PropertyId::from(0_u16)) {
                PropertyText::Recorded(decoded) => intern_text(words, decoded),
                PropertyText::Unrecorded => {
                    intern_span(words, input.source, input.tree.span_of(child))
                }
            };
            Some(ShapeWord::Token { kind: bits, text })
        }
        Kind::Token(_) => Some(ShapeWord::Token {
            kind: bits,
            text: intern_span(words, input.source, input.tree.span_of(child)),
        }),
    }
}

/// Stages all shape words for one AST node into `shapes.index`.
fn push_node_key(
    input: TreeShapeInput<'_>,
    at: Position,
    node_kind: Kind,
    shapes: &mut ShapeTable,
    words: &mut Dictionary,
) -> KeyCompleteness {
    let mut status = KeyCompleteness::Whole;
    let bits = input.tree.kind_of(at);
    if KeysService.push_key_word(&mut shapes.index, ShapeWord::Kind(bits))
        == KeyWordPush::IndexPartial
    {
        status = KeyCompleteness::Partial;
    }
    let mut has_numeric = Flag::Lowered;
    if node_kind == Kind::Node(Node::Literal) {
        for property in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
            if let PropertyText::Recorded(value) = input.tree.property_of(at, property) {
                if property == NUMERIC_VALUE {
                    has_numeric = Flag::Raised;
                }
                let text = intern_text(words, value);
                if KeysService
                    .push_key_word(&mut shapes.index, ShapeWord::Property { property, text })
                    == KeyWordPush::IndexPartial
                {
                    status = KeyCompleteness::Partial;
                }
            }
        }
    }
    for &child in input.tree.children_of(at) {
        let word = match is_token_bit(input.token_bits, child) {
            Leaf::Node => {
                let child_idx = usize::try_from(u32::from(child)).unwrap_or(usize::MAX);
                let Some(class) = shapes.classes.get(child_idx).copied().flatten() else {
                    return KeyCompleteness::Partial;
                };
                ShapeWord::Child {
                    field: NO_FIELD,
                    child: class,
                }
            }
            Leaf::Token => match token_shape_word(input, child, has_numeric, words) {
                Some(word) => word,
                None => continue,
            },
        };
        if KeysService.push_key_word(&mut shapes.index, word) == KeyWordPush::IndexPartial {
            status = KeyCompleteness::Partial;
        }
    }
    status
}

/// Populates `shapes.classes` bottom-up over `0..own_count` directly from `input.tree`.
fn compute_tree_shapes(
    input: TreeShapeInput<'_>,
    own_count: Count,
    shapes: &mut ShapeTable,
    words: &mut Dictionary,
) -> KeyCompleteness {
    let count = usize::from(own_count);
    KeysService.clear_keys(&mut shapes.index);
    shapes.classes.clear();
    if shapes.classes.try_reserve(count).is_err() {
        return KeyCompleteness::Partial;
    }
    shapes.classes.resize(count, None);
    for raw in (0_usize..count).rev() {
        let Ok(pos_raw) = u32::try_from(raw) else {
            return KeyCompleteness::Partial;
        };
        let at = Position::from(pos_raw);
        if is_token_bit(input.token_bits, at) == Leaf::Token {
            continue;
        }
        let node_kind = kind_of(input.tree.kind_of(at));
        if let Some(inner) = parenthesized_child(input, at, node_kind) {
            let inner_idx = usize::try_from(u32::from(inner)).unwrap_or(usize::MAX);
            let class = shapes.classes.get(inner_idx).copied().flatten();
            if let Some(slot) = shapes.classes.get_mut(raw) {
                *slot = class;
            }
            continue;
        }
        if push_node_key(input, at, node_kind, shapes, words) == KeyCompleteness::Partial {
            return KeyCompleteness::Partial;
        }
        let class = KeysService.intern_key(&mut shapes.index, at);
        if let Some(slot) = shapes.classes.get_mut(raw) {
            *slot = Some(class);
        }
    }
    KeyCompleteness::Whole
}

/// Emits one `ExpressionShapeRow` per non-root own AST node in `shapes.classes`.
fn emit_rows_for_root(
    input: TreeShapeInput<'_>,
    root: Position,
    shapes: &ShapeTable,
    rows: &mut impl Rows<ExpressionShapeRow>,
) {
    for (raw, &class) in shapes.classes.iter().enumerate() {
        let Some(shape) = class else {
            continue;
        };
        let Ok(pos_raw) = u32::try_from(raw) else {
            continue;
        };
        let expression = Position::from(pos_raw);
        if expression == root || is_token_bit(input.token_bits, expression) != Leaf::Node {
            continue;
        }
        rows.write(ExpressionShapeRow {
            id: CellsService.node_id(input.file, expression),
            shape: CellsService.node_id(input.file, shape),
            file: input.file,
            span: input.tree.span_of(expression),
        });
    }
}
