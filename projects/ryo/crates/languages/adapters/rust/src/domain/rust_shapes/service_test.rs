//! Unit tests for the `rust_shapes` domain service.

use super::interface::RustShapes as _;
use super::service::RustShapesService;
use super::types::TreeShapeInput;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ShapeTable;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, TokenBitWord};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, EmbeddedMapping, EmbeddedText, ExpressionShapeRow, FileId, FileTree,
    FrozenDictionary, Missing, NO_FIELD, NameText, Offset, Position, ReportText, Rows,
    TreeWrite as _, finished, layer, writer,
};

/// Collects emitted rows and partiality reports from `RustShapesService::fill_tree`.
#[derive(Default)]
struct CollectedShapes {
    /// Emitted rows.
    rows: Vec<ExpressionShapeRow>,
    /// Count of partial notifications received.
    partials: usize,
}

impl Rows<ExpressionShapeRow> for CollectedShapes {
    fn write(&mut self, row: ExpressionShapeRow) {
        self.rows.push(row);
    }

    fn partial(&mut self, _reason: ReportText<'_>, _missing: Missing) {
        self.partials = self.partials.saturating_add(1_usize);
    }

    fn partial_at(&mut self, _file: FileId, _reason: ReportText<'_>, _missing: Missing) {
        self.partials = self.partials.saturating_add(1_usize);
    }
}

/// Scenarios exercising `RustShapesService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Clean tree with identical expressions shares equivalence class and releases shapes.
    CleanTree,
    /// Incomplete syntax tree reports partiality and writes zero rows.
    IncompleteTree,
    /// Tree with embedded macro expansion segment excludes embedded nodes (`own_end < element_count`).
    EmbeddedSegmentExcluded,
}

/// Case table for `rust_shapes`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("fills_shape_classes_and_releases_table_for_clean_tree"),
        word: Word::Succeeds,
        input: || Scenario::CleanTree,
        expect: Expect::Value("matched"),
    },
    Case {
        name: CaseName("reports_partial_for_incomplete_syntax_tree"),
        word: Word::Succeeds,
        input: || Scenario::IncompleteTree,
        expect: Expect::Value("partial"),
    },
    Case {
        name: CaseName("excludes_embedded_macro_segments_from_shape_classes"),
        word: Word::Succeeds,
        input: || Scenario::EmbeddedSegmentExcluded,
        expect: Expect::Value("own-only"),
    },
];

/// Sets the token bit at `pos` in `bits`.
fn mark_token(bits: &mut Vec<TokenBitWord>, pos: u32) {
    let idx = usize::try_from(pos).unwrap_or(usize::MAX);
    let word = idx / 64_usize;
    if word >= bits.len() {
        bits.resize(word.saturating_add(1_usize), TokenBitWord(0_u64));
    }
    if let Some(slot) = bits.get_mut(word) {
        slot.0 |= 1_u64 << (idx % 64_usize);
    }
}

/// Builds a small `FileTree` and token bitmask for `scenario`.
fn build_sample_tree(scenario: Scenario) -> (FileTree, Vec<TokenBitWord>) {
    let mut tree = FileTree::default();
    let mut bits = Vec::new();
    let mut w = writer(&mut tree, Count::from(256_usize));
    w.enter_node(
        kind_bits(Kind::Node(Node::SourceFile)),
        NO_FIELD,
        Offset::from(0_u32),
    );
    w.enter_node(
        kind_bits(Kind::Node(Node::PathExpr)),
        NO_FIELD,
        Offset::from(0_u32),
    );
    w.enter_node(
        kind_bits(Kind::Token(Token::Ident)),
        NO_FIELD,
        Offset::from(0_u32),
    );
    mark_token(&mut bits, 2_u32);
    w.leave_node(Offset::from(1_u32));
    w.leave_node(Offset::from(1_u32));
    w.enter_node(
        kind_bits(Kind::Node(Node::PathExpr)),
        NO_FIELD,
        Offset::from(2_u32),
    );
    w.enter_node(
        kind_bits(Kind::Token(Token::Ident)),
        NO_FIELD,
        Offset::from(2_u32),
    );
    mark_token(&mut bits, 4_u32);
    w.leave_node(Offset::from(3_u32));
    w.leave_node(Offset::from(3_u32));
    w.leave_node(Offset::from(3_u32));

    match scenario {
        Scenario::CleanTree => {}
        Scenario::IncompleteTree => {
            w.diagnose(
                Offset::from(0_u32),
                Offset::from(1_u32),
                NameText::from("syntax error"),
            );
        }
        Scenario::EmbeddedSegmentExcluded => {
            let _embedded = w.embed(
                Position::from(1_u32),
                EmbeddedText {
                    text: NameText::from(""),
                    mapping: EmbeddedMapping::Exact(Offset::from(0_u32)),
                },
            );
            w.enter_node(
                kind_bits(Kind::Node(Node::PathExpr)),
                NO_FIELD,
                Offset::from(0_u32),
            );
            w.leave_node(Offset::from(1_u32));
        }
    }
    let _built = finished(&mut w);
    (tree, bits)
}

/// Runs one `rust_shapes` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    let source = b"a a";
    let (tree, bits) = build_sample_tree(scenario);

    let mut shapes = ShapeTable::default();
    let frozen = FrozenDictionary::default();
    let mut words = layer(&frozen);
    let mut out = CollectedShapes::default();
    RustShapesService.fill_tree(
        TreeShapeInput {
            tree: &tree,
            token_bits: &bits,
            source: ByteSlice::from(&source[..]),
            file: FileId::from(0_u32),
        },
        &mut shapes,
        &mut words,
        &mut out,
    );
    assert_eq!(
        shapes.classes.len(),
        0_usize,
        "shapes table must be released after fill"
    );

    match scenario {
        Scenario::CleanTree => {
            assert_eq!(out.partials, 0_usize);
            assert_eq!(out.rows.len(), 2_usize);
            assert_eq!(out.rows[0].shape, out.rows[1].shape);
            "matched"
        }
        Scenario::IncompleteTree => {
            assert_eq!(out.partials, 1_usize);
            assert_eq!(out.rows.len(), 0_usize);
            "partial"
        }
        Scenario::EmbeddedSegmentExcluded => {
            assert_eq!(out.partials, 0_usize);
            assert_eq!(
                out.rows.len(),
                2_usize,
                "embedded macro segment nodes must be excluded"
            );
            "own-only"
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
