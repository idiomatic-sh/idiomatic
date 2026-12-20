//! Implementation of `ExpressionShapesServicePort`: emits TypeScript structural shape words into a `ShapeKeyBuffer`.
use super::interface::ExpressionShapeRowsServicePort;
use super::interface::ExpressionShapesServicePort;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE, SHAPES_INCOMPLETE};
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::ExpressionShapeRow;
use ryo_language::FieldCode;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
use ryo_language::RowsServicePort;
use ryo_language::author::concepts::key_classes::interface::ClassifyServicePort as _;
use ryo_language::author::concepts::key_classes::interface::KeyClassesServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::keys::types::KeyBatch;
use ryo_language::author::concepts::keys::types::KeyStep;
use ryo_language::author::concepts::keys::types::KeyWordPush;
use ryo_language::author::concepts::keys::types::RetainedKeyIndex;
use ryo_language::author::concepts::keys::types::ShapeWord;
use ryo_language::author::concepts::keys::types::StructuralKeySlot;

/// Reads expression shapes with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ExpressionShapesService<
    Owner,
    V = (),
    S = (),
    N = (),
    M = (),
    K = (),
    Sessions = (),
    Output = (),
> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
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
    /// Per-file structural classification policy.
    sessions: Sessions,
}

impl<I, V, S, N, M, K, Sessions> ExpressionShapesService<I, V, S, N, M, K, Sessions>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(
        instruments: I,
        views: V,
        syntax: S,
        names: N,
        model: M,
        keys: K,
        sessions: Sessions,
    ) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            names,
            model,
            keys,
            sessions,
        }
    }
}

/// Looks up the equivalence class already assigned to `child`.
fn class_of(key: &ShapeKeyBuffer<'_>, child: Position) -> Option<Position> {
    let Ok(slot) = usize::try_from(u32::from(child)) else {
        return None;
    };
    match key.classes.get(slot)? {
        StructuralKeySlot::Class(pos) => Some(*pos),
        StructuralKeySlot::Skipped => None,
    }
}

impl<I, V, S, N, M, K, Sessions> ExpressionShapesService<I, V, S, N, M, K, Sessions>
where
    I: Instruments,
    K: Keys + Clone + Send + Sync + 'static,
    Sessions: KeyClassesServicePort + Clone + Send + Sync + 'static,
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
        tree: &TypeScriptFile<'_>,
        at: Position,
        symbols: &mut WordSink<'_>,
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
                    crate::domain::syntax_reading::types::DecodedText::Decoded(decoded) => {
                        self.syntax.derived(symbols, decoded)
                    }
                    crate::domain::syntax_reading::types::DecodedText::Absent => {
                        self.syntax.spelling(tree, symbols, at)
                    }
                },
            }),
        }
    }
}
impl<I, V, S, N, M, K, Sessions> ExpressionShapesServicePort
    for ExpressionShapesService<I, V, S, N, M, K, Sessions>
where
    I: Instruments,
    K: Keys + Clone + Send + Sync + 'static,
    Sessions: KeyClassesServicePort + Clone + Send + Sync + 'static,
    M: ModelServicePort<Instruments = I>,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    type ExpressionShapeRows<'a, Out: RowsServicePort<ExpressionShapeRow> + 'a>
        = ExpressionShapesService<&'a Self, (), (), (), (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn words(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        symbols: &mut WordSink<'_>,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> super::types::ShapeWordsOutcome {
        self.push_word(key, ShapeWord::Kind(self.syntax.kind_bits(tree, at)));
        let numeric = Option::from(self.syntax.property_of(tree, at, NUMERIC_VALUE));
        for property in [NUMERIC_KIND, NUMERIC_VALUE] {
            if let crate::domain::syntax_reading::types::ElementProperty::Recorded(raw) =
                self.syntax.property_of(tree, at, property)
            {
                let text = self.syntax.derived(symbols, raw);
                self.push_word(key, ShapeWord::Property { property, text });
            }
        }
        for child in self.syntax.children(tree, at) {
            let word = match self.syntax.is_token(tree, child) {
                Leaf::Node => {
                    let Some(child_class) = class_of(key, child) else {
                        return super::types::ShapeWordsOutcome::MissingChild;
                    };
                    ShapeWord::Child {
                        field: FieldCode::NO_FIELD,
                        child: child_class,
                    }
                }
                Leaf::Token => match self.token_word(tree, child, symbols, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            self.push_word(key, word);
        }
        super::types::ShapeWordsOutcome::Emitted
    }
}

impl<I, V, S, N, M, K, Sessions, Out: RowsServicePort<ExpressionShapeRow>>
    ExpressionShapeRowsServicePort
    for ExpressionShapesService<
        &ExpressionShapesService<I, V, S, N, M, K, Sessions>,
        (),
        (),
        (),
        (),
        (),
        (),
        &mut Out,
    >
where
    I: Instruments,
    K: Keys + Clone + Send + Sync + 'static,
    Sessions: KeyClassesServicePort + Clone + Send + Sync + 'static,
    M: ModelServicePort<Instruments = I>,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn expression_shape_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionShapesService.expression_shape_rows)
        )));
        'projection: {
            if usize::from(FileSummary::from(file.table).errors) != 0 {
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            let mut shapes = file.model.shapes.borrow_mut();
            let shapes = &mut *shapes;
            // `FileColumns` lays out all main-segment AST nodes densely in `0..node_count()` followed by
            // tokens in `node_count()..own_end()`. When no embedded segments exist (all TypeScript
            // files), sizing to `node_count()` avoids allocating or scanning token slots; if a tree
            // carries embedded segments (`own_end < element_count`), fall back to `element_count()`.
            let element_count = usize::from(FileSummary::from(file.table).elements);
            let has_embedded = usize::try_from(u32::from(FileSummary::from(file.table).own_end))
                .unwrap_or(usize::MAX)
                != element_count;
            let count = if has_embedded {
                element_count
            } else {
                usize::from(FileSummary::from(file.table).nodes)
            };
            let result = Sessions::Session::from((
                &reader.sessions,
                &mut shapes.index,
                &mut shapes.classes,
                |at: Position,
                 index: &mut RetainedKeyIndex<Position, ShapeWord>,
                 classes: &[StructuralKeySlot]| {
                    if reader.syntax.is_token(file, at) == Leaf::Token {
                        return KeyStep::Skipped;
                    }
                    let mut sink = ShapeKeyBuffer {
                        index,
                        classes,
                        completeness: KeyCompleteness::Whole,
                    };
                    let found = reader.words(file, at, &mut words, &mut sink);
                    if found != super::types::ShapeWordsOutcome::Emitted
                        || sink.completeness != KeyCompleteness::Whole
                    {
                        KeyStep::Refused
                    } else {
                        KeyStep::Built
                    }
                },
            ))
            .classify(Count::from(count));
            if result == KeyBatch::Partial {
                reader.model.release_shapes(shapes);
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let root = Position::from(0);
            for raw in 0..count {
                let expression = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
                if reader.syntax.is_token(file, expression) == Leaf::Token || expression == root {
                    continue;
                }
                let Some(StructuralKeySlot::Class(shape)) = shapes.classes.get(raw).copied() else {
                    continue;
                };
                rows.write(ExpressionShapeRow {
                    id: reader.views.node_cell(file, expression),
                    shape: reader.views.node_cell(file, shape),
                    file: file.file,
                    span: reader.views.span_at(file, expression),
                });
            }
            reader.model.release_shapes(shapes);
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for ExpressionShapesService<&'a Worker, (), (), (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            names: (),
            model: (),
            keys: (),
            sessions: (),
        }
    }
}
