//! Implementation of `ExpressionShapesServicePort`: emits TypeScript structural shape words into a `ShapeKeyBuffer`.

use super::interface::ExpressionShapesServicePort;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::{
    Count, KeyBatch, KeyBatchService, KeyBatches as _, KeyStep, Missing, ReportText, TreeRead as _,
    TreeText as _,
};
use ryo_language::{KeyWordPush, Keys, NO_FIELD, NameText, Position, ShapeWord};

/// Reads expression shapes with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ExpressionShapesService<I, V, S, N, M, K> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-owned index manager.
    model: M,
    /// Selected structural key writer.
    keys: K,
}

impl<I, V, S, N, M, K> ExpressionShapesService<I, V, S, N, M, K>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(
        instruments: I,
        views: V,
        syntax: S,
        names: N,
        model: M,
        keys: K,
    ) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            model,
            keys,
        }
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

impl<I, V, S, N, M, K> ExpressionShapesService<I, V, S, N, M, K>
where
    I: ryo_language::Instruments,
    K: Keys + Clone + Send + Sync + 'static,
    M: ModelServicePort<Instruments = I>,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    /// Appends one shape word into `key`, marking partial completeness if index capacity is reached.
    fn push_word(&self, key: &mut ShapeKeyBuffer<'_>, word: ShapeWord) {
        if self.keys.push_key_word(key.index, word) == KeyWordPush::IndexPartial {
            key.completeness = KeyCompleteness::Partial;
        }
    }

    /// Shape word contributed by a token, or `None` for comments, gaps, parentheses, or redundant numeric digits.
    fn token_word(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        numeric: Option<NameText<'_>>,
    ) -> Option<ShapeWord> {
        match self.syntax.kind(tree, at) {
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
                kind: self.syntax.kind_bits(tree, at),
                text: match self.syntax.decoded_of(tree, at) {
                    Some(decoded) => self.syntax.derived(symbols, decoded),
                    None => self.syntax.spelling(tree, symbols, at),
                },
            }),
        }
    }
}
impl<I, V, S, N, M, K> ExpressionShapesServicePort for ExpressionShapesService<I, V, S, N, M, K>
where
    I: ryo_language::Instruments,
    K: Keys + Clone + Send + Sync + 'static,
    M: ModelServicePort<Instruments = I>,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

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
            let mut words = self.syntax.word_sink(words, &mut word_buf);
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
            let result = KeyBatchService::new(&self.instruments).classify(
                &mut shapes.index,
                &mut shapes.classes,
                Count::from(count),
                |at, index, classes| {
                    if self.syntax.is_token(file, at) == Leaf::Token {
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
                self.model.release_shapes(shapes);
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let root = Position::from(0);
            for raw in 0..count {
                let expression = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
                if self.syntax.is_token(file, expression) == Leaf::Token || expression == root {
                    continue;
                }
                let Some(ryo_language::StructuralKeySlot::Class(shape)) =
                    shapes.classes.get(raw).copied()
                else {
                    continue;
                };
                rows.write(ryo_language::ExpressionShapeRow {
                    id: self.views.node_cell(file, expression),
                    shape: self.views.node_cell(file, shape),
                    file: file.file,
                    span: self.views.span_at(file, expression),
                });
            }
            self.model.release_shapes(shapes);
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
        self.push_word(key, ShapeWord::Kind(self.syntax.kind_bits(tree, at)));
        let numeric = self.syntax.property_of(tree, at, NUMERIC_VALUE);
        for property in [NUMERIC_KIND, NUMERIC_VALUE] {
            if let Some(raw) = self.syntax.property_of(tree, at, property) {
                let text = self.syntax.derived(symbols, raw);
                self.push_word(key, ShapeWord::Property { property, text });
            }
        }
        for child in self.syntax.children(tree, at) {
            let word = match self.syntax.is_token(tree, child) {
                Leaf::Node => ShapeWord::Child {
                    field: NO_FIELD,
                    child: class_of(key, child)?,
                },
                Leaf::Token => match self.token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            self.push_word(key, word);
        }
        Some(())
    }
}
