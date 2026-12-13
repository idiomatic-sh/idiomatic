//! Implementation of `ExpressionShapes`: emits TypeScript structural shape words into a `ShapeKeyBuffer`.

use super::interface::ExpressionShapes;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{
    Count, KeyBatch, KeyBatchService, KeyBatches as _, KeyStep, Missing, ReportText, TreeRead as _,
    TreeText as _,
};
use ryo_language::{KeyWordPush, Keys as _, KeysService, NO_FIELD, NameText, Position, ShapeWord};

/// Whole-file expression shape projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ExpressionShapesService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> ExpressionShapesService<'i, I, N> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
    /// Shape word contributed by a token, or `None` for comments, gaps, parentheses, or redundant numeric digits.
    fn token_word(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        numeric: Option<NameText<'_>>,
    ) -> Option<ShapeWord> {
        match SyntaxReadingService.kind(tree, at) {
            Kind::Token(Token::Line | Token::Block)
            | Kind::Extra(_)
            | Kind::Node(_)
            | Kind::Pattern(_) => None,
            Kind::Token(Token::Numeric) if numeric.is_some() => None,
            Kind::Token(Token::Punctuator)
                if PARENTHESES
                    .iter()
                    .any(|marker| marker.0 == self.names.text(tree, at).0) =>
            {
                None
            }
            Kind::Token(_) => Some(ShapeWord::Token {
                kind: SyntaxReadingService.kind_bits(tree, at),
                text: match SyntaxReadingService.decoded_of(tree, at) {
                    Some(decoded) => SyntaxReadingService.derived(symbols, decoded),
                    None => SyntaxReadingService.spelling(tree, symbols, at),
                },
            }),
        }
    }
}

/// Appends one shape word into `key`, marking partial completeness if index capacity is reached.
fn push_word(key: &mut ShapeKeyBuffer<'_>, word: ShapeWord) {
    if KeysService.push_key_word(key.index, word) == KeyWordPush::IndexPartial {
        key.completeness = KeyCompleteness::Partial;
    }
}

/// Looks up the equivalence class already assigned to `child`.
fn class_of(key: &ShapeKeyBuffer<'_>, child: Position) -> Option<Position> {
    let Ok(slot) = usize::try_from(u32::from(child)) else {
        return None;
    };
    match key.classes.get(slot)? {
        ryo_language::StructuralKeySlot::Class(pos) => Some(*pos),
        ryo_language::StructuralKeySlot::Skipped => None,
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> ExpressionShapes
    for ExpressionShapesService<'_, I, N>
{
    fn expression_shape_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionShapesService.expression_shape_rows)
            )));
        'projection: {
            if usize::from(file.table.syntax_error_count()) != 0 {
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            let mut shapes = file.model.shapes.borrow_mut();
            let shapes = &mut *shapes;
            // `FileTree` lays out all main-segment AST nodes densely in `0..node_count()` followed by
            // tokens in `node_count()..own_end()`. When no embedded segments exist (all TypeScript
            // files), sizing to `node_count()` avoids allocating or scanning token slots; if a tree
            // carries embedded segments (`own_end < element_count`), fall back to `element_count()`.
            let element_count = usize::from(file.table.element_count());
            let has_embedded = usize::try_from(u32::from(file.table.own_end()))
                .unwrap_or(usize::MAX)
                != element_count;
            let count = if has_embedded {
                element_count
            } else {
                usize::from(file.table.node_count())
            };
            let result = KeyBatchService::new(self.instruments).classify(
                &mut shapes.index,
                &mut shapes.classes,
                Count::from(count),
                |at, index, classes| {
                    if SyntaxReadingService.is_token(file, at) == Leaf::Token {
                        return KeyStep::Skipped;
                    }
                    let mut sink = ShapeKeyBuffer {
                        index,
                        classes,
                        completeness: KeyCompleteness::Whole,
                    };
                    let found = self.words(file, at, &mut words, &mut sink);
                    if found.is_none() || sink.completeness != KeyCompleteness::Whole {
                        KeyStep::Refused
                    } else {
                        KeyStep::Built
                    }
                },
            );
            if result == KeyBatch::Partial {
                ModelService.release_shapes(shapes);
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let root = Position::from(0);
            for raw in 0..count {
                let expression = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
                if SyntaxReadingService.is_token(file, expression) == Leaf::Token
                    || expression == root
                {
                    continue;
                }
                let Some(ryo_language::StructuralKeySlot::Class(shape)) =
                    shapes.classes.get(raw).copied()
                else {
                    continue;
                };
                rows.write(ryo_language::ExpressionShapeRow {
                    id: FileViewService.node_cell(file, expression),
                    shape: FileViewService.node_cell(file, shape),
                    file: file.file,
                    span: FileViewService.span_at(file, expression),
                });
            }
            ModelService.release_shapes(shapes);
        }
        self.instruments.leave(start, &[]);
    }

    fn words(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()> {
        push_word(
            key,
            ShapeWord::Kind(SyntaxReadingService.kind_bits(tree, at)),
        );
        let numeric = SyntaxReadingService.property_of(tree, at, NUMERIC_VALUE);
        for property in [NUMERIC_KIND, NUMERIC_VALUE] {
            if let Some(raw) = SyntaxReadingService.property_of(tree, at, property) {
                let text = SyntaxReadingService.derived(symbols, raw);
                push_word(key, ShapeWord::Property { property, text });
            }
        }
        for child in SyntaxReadingService.children(tree, at) {
            let word = match SyntaxReadingService.is_token(tree, child) {
                Leaf::Node => ShapeWord::Child {
                    field: NO_FIELD,
                    child: class_of(key, child)?,
                },
                Leaf::Token => match self.token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            push_word(key, word);
        }
        Some(())
    }
}
