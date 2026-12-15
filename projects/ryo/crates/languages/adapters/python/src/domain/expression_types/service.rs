//! Project inferred basic types into whole-file and keyed relation rows.
use super::interface::ExpressionTypesServicePort;
use crate::domain::expression_types::types::Resolution;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::{service as syntax, types as syntax_types};
use ryo_language::{
    CellWord, Dictionary, Element, ExpressionTypeRow, Instruments, NameText, PointName, Position,
    Rows,
};

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionTypesService<I, N, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    ExpressionTypesService<I, N, Voc>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort> ExpressionTypesServicePort
    for ExpressionTypesService<I, N, Voc>
{
    fn type_rows(
        &self,
        file: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        id: Position,
        found: &Resolution,
        rows: &mut impl Rows<ExpressionTypeRow>,
    ) {
        if syntax::category_of(syntax_types::kind_of(Element::from((file.table, id)).kind))
            != Category::Expression
        {
            return;
        }
        let mut write = |resolution: NameText<'static>, kind: NameText<'static>| {
            rows.write(ExpressionTypeRow {
                id: self.nodes.node_cell(file, id),
                resolution: self.spelling.fixed_word(words, memo, resolution),
                type_: self.spelling.fixed_word(words, memo, kind),
                file: file.file,
                span: self.nodes.span_at(file, id),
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
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<ExpressionTypeRow>,
    ) {
        let Some(place) = self.nodes.keyed_place(file.file, file.tree, key) else {
            return;
        };
        if let Some(found) = types.get(usize::from(self.nodes.index_of(place))) {
            let id = self.nodes.table_id(file.tree.segments, place);
            self.type_rows(file, words, memo, id, found, rows);
        }
    }

    fn expression_type_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        types: &[Resolution],
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<ExpressionTypeRow>,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpressionTypeWriter.expression_type_rows)
        )));
        for (place, found) in types.iter().enumerate() {
            let place = Position::from(u32::try_from(place).unwrap_or(u32::MAX));
            let id = self.nodes.table_id(syntax.tree.segments, place);
            self.type_rows(syntax, words, memo, id, found, rows);
        }

        self.instruments.leave(mark, &[]);
    }
}
