//! Project inferred basic types into whole-file and keyed relation rows.
use super::interface::{ExpressionTypesProjectionServicePort, ExpressionTypesServicePort};
use super::types::ExpressionTypesInputs;
use crate::domain::expression_types::types::Resolution;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::NodePosition;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::types as syntax_types;
use ryo_language::CellWord;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::ExpressionTypeRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableOrdinal;

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionTypesService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    types: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    ExpressionTypesService<I, ExpressionTypesInputs<N, Voc>>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            types: ExpressionTypesInputs { spelling, nodes },
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort> ExpressionTypesServicePort
    for ExpressionTypesService<I, ExpressionTypesInputs<N, Voc>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = ExpressionTypesService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: ExpressionTypesServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for ExpressionTypesService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((types, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            types,
            rows,
            instruments: types.instruments(),
        }
    }
}
impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort, Out>
    ExpressionTypesProjectionServicePort<Out>
    for ExpressionTypesService<
        &I,
        &ExpressionTypesService<I, ExpressionTypesInputs<N, Voc>>,
        &mut Out,
    >
{
    fn type_rows(
        &mut self,
        file: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        id: Position,
        found: &Resolution,
    ) where
        Out: Rows<ExpressionTypeRow>,
    {
        if Category::from(syntax_types::kind_of(Element::from((file.table, id)).kind))
            != Category::Expression
        {
            return;
        }
        let mut write = |resolution: NameText<'static>, kind: NameText<'static>| {
            self.rows.write(ExpressionTypeRow {
                id: self.types.types.nodes.node_cell(file, id),
                resolution: self
                    .types
                    .types
                    .spelling
                    .fixed_word(words, memo, resolution),
                type_: self.types.types.spelling.fixed_word(words, memo, kind),
                file: file.file,
                span: self.types.types.nodes.span_at(file, id),
            });
        };
        let name = crate::domain::expression_types::constants::name;
        let (label, none) = (NameText::from, NameText::from(super::constants::NO_TYPE));
        match found {
            Resolution::Atom(kind) => write(label(super::constants::ATOM), name(*kind)),
            Resolution::Union(kinds) => {
                for kind in kinds {
                    write(label(super::constants::UNION), name(*kind));
                }
            }
            Resolution::Unknown => write(label(super::constants::UNKNOWN), none),
            Resolution::TypeError => write(label(super::constants::TYPE_ERROR), none),
        }
    }

    fn keyed_types(
        &mut self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<ExpressionTypeRow>,
    {
        let NodePosition::Present(place) = self
            .types
            .types
            .nodes
            .keyed_place(file.file, file.tree, key)
        else {
            return;
        };
        if let Some(found) = types.get(usize::from(self.types.types.nodes.index_of(place))) {
            let id = self.types.types.nodes.table_id(file.tree.segments, place);
            self.type_rows(file, words, memo, id, found);
        }
    }

    fn expression_type_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<ExpressionTypeRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionTypeWriter.expression_type_rows)
        )));
        for (place, found) in types.iter().enumerate() {
            let place = Position::from(TableOrdinal::from_index(place).0);
            let id = self.types.types.nodes.table_id(syntax.tree.segments, place);
            self.type_rows(syntax, words, memo, id, found);
        }

        self.instruments.leave(mark, &[]);
    }
}
