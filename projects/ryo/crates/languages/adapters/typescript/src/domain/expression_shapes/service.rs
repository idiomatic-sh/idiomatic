//! Implementation of `ExpressionShapesServicePort`: emits TypeScript structural shape words into a `ShapeKeyBuffer`.
use super::interface::ExpressionShapeRowsServicePort;
use super::interface::ExpressionShapesServicePort;
use super::types::{KeyCompleteness, ShapeKeyBuffer};
use crate::domain::fields::constants::PARENTHESES;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE, SHAPES_INCOMPLETE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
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
use ryo_language::Symbol;
use ryo_language::author::concepts::key_classes::interface::ClassifyServicePort as _;
use ryo_language::author::concepts::key_classes::interface::KeyClassesServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::keys::types::KeyBatch;
use ryo_language::author::concepts::keys::types::KeyStep;
use ryo_language::author::concepts::keys::types::KeyTextSymbol;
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
    #[inline]
    fn push_word(&self, key: &mut ShapeKeyBuffer<'_>, word: ShapeWord) {
        if self.keys.push_key_word(key.index, word) == KeyWordPush::IndexPartial {
            key.completeness = KeyCompleteness::Partial;
        }
    }

    /// Interns one pass-local shape text into `key.index`, marking partial completeness on refusal.
    #[inline]
    fn intern_shape_text(
        &self,
        key: &mut ShapeKeyBuffer<'_>,
        text: NameText<'_>,
    ) -> Option<Symbol> {
        match self.keys.intern_key_text(key.index, text) {
            KeyTextSymbol::Interned(symbol) => Some(symbol),
            KeyTextSymbol::IndexPartial => {
                key.completeness = KeyCompleteness::Partial;
                None
            }
        }
    }

    /// Shape word contributed by a token, or `None` for comments, gaps, parentheses, or redundant numeric digits.
    #[inline]
    fn token_word(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        key: &mut ShapeKeyBuffer<'_>,
        numeric: Option<NameText<'_>>,
    ) -> Option<ShapeWord> {
        let bits = self.syntax.kind_bits(tree, at);
        let token = match syntax_types::kind_of(bits) {
            Kind::Token(Token::Line | Token::Block)
            | Kind::Extra(_)
            | Kind::Node(_)
            | Kind::Pattern(_) => return None,
            Kind::Token(Token::Numeric) if numeric.is_some() => return None,
            Kind::Token(Token::Punctuator) => {
                let text = self.names.text(tree, at).0;
                if PARENTHESES.iter().any(|marker| marker.0 == text) {
                    return None;
                }
                let symbol = self.intern_shape_text(key, NameText::from(text))?;
                return Some(ShapeWord::Token {
                    kind: bits,
                    text: symbol,
                });
            }
            Kind::Token(token) => token,
        };
        let spelling = match token {
            Token::Identifier
            | Token::PrivateIdentifier
            | Token::Keyword
            | Token::Template
            | Token::String => self
                .syntax
                .decoded_of(tree, at)
                .unwrap_or_else(|| self.syntax.written(tree, at)),
            Token::Boolean
            | Token::Null
            | Token::Numeric
            | Token::Punctuator
            | Token::RegularExpression
            | Token::JsxIdentifier
            | Token::JsxText
            | Token::Line
            | Token::Block => self.syntax.written(tree, at),
        };
        let symbol = self.intern_shape_text(key, spelling)?;
        Some(ShapeWord::Token {
            kind: bits,
            text: symbol,
        })
    }

    /// Emits all shape words for `at` into `key` using the pass-local text pool.
    #[inline]
    fn build_words(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()> {
        let bits = self.syntax.kind_bits(tree, at);
        self.push_word(key, ShapeWord::Kind(bits));
        let mut numeric = None;
        if syntax_types::kind_of(bits) == Kind::Node(Node::Literal) {
            for property in [NUMERIC_KIND, NUMERIC_VALUE] {
                if let Some(raw) = self.syntax.property_of(tree, at, property) {
                    if property == NUMERIC_VALUE {
                        numeric = Some(raw);
                    }
                    let text = self.intern_shape_text(key, raw)?;
                    self.push_word(key, ShapeWord::Property { property, text });
                }
            }
        }
        for child in self.syntax.children(tree, at) {
            let word = match self.syntax.is_token(tree, child) {
                Leaf::Node => ShapeWord::Child {
                    field: FieldCode::NO_FIELD,
                    child: class_of(key, child)?,
                },
                Leaf::Token => match self.token_word(tree, child, key, numeric) {
                    Some(word) => word,
                    None => continue,
                },
            };
            self.push_word(key, word);
        }
        Some(())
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
        key: &mut ShapeKeyBuffer<'_>,
    ) -> Option<()> {
        self.build_words(tree, at, key)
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
    fn expression_shape_rows(&mut self, file: &TypeScriptFile<'_>) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionShapesService.expression_shape_rows)
        )));
        'projection: {
            let summary = FileSummary::from(file.table);
            if usize::from(summary.errors) != 0 {
                rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                break 'projection;
            }
            let mut shapes = file.model.shapes.borrow_mut();
            let shapes = &mut *shapes;
            // `FileColumns` lays out all main-segment AST nodes densely in `0..node_count()` followed by
            // tokens in `node_count()..own_end()`. When no embedded segments exist (all TypeScript
            // files), sizing to `node_count()` avoids allocating or scanning token slots; if a tree
            // carries embedded segments (`own_end < element_count`), fall back to `element_count()`.
            let element_count = usize::from(summary.elements);
            let has_embedded =
                usize::try_from(u32::from(summary.own_end)).unwrap_or(usize::MAX) != element_count;
            let count = if has_embedded {
                element_count
            } else {
                usize::from(summary.nodes)
            };
            let result = Sessions::Session::from((
                &reader.sessions,
                &mut shapes.index,
                &mut shapes.classes,
                |at: Position,
                 index: &mut RetainedKeyIndex<Position, ShapeWord>,
                 classes: &[StructuralKeySlot]| {
                    if has_embedded && reader.syntax.is_token(file, at) == Leaf::Token {
                        return KeyStep::Skipped;
                    }
                    let mut sink = ShapeKeyBuffer {
                        index,
                        classes,
                        completeness: KeyCompleteness::Whole,
                    };
                    let found = reader.words(file, at, &mut sink);
                    if found.is_none() || sink.completeness != KeyCompleteness::Whole {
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
            for (raw, &slot) in shapes.classes.iter().enumerate().skip(1) {
                let StructuralKeySlot::Class(shape) = slot else {
                    continue;
                };
                let expression = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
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
