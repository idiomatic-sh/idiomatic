//! Project inferred basic types into whole-file and keyed relation rows.

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use crate::domain::syntax::service::{category_of, kind_of};
use ryo_language::TreeRead as _;

use crate::domain::expression_types::types::Resolution;

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct ExpressionTypesService<I, N, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> ExpressionTypesService<I, N, Voc>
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

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> super::interface::ExpressionTypesServicePort for ExpressionTypesService<I, N, Voc>
{
    fn type_rows(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        memo: &mut FixedWords,
        id: ryo_language::Position,
        found: &Resolution,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    ) {
        if category_of(kind_of((file.table).kind_of(id))) != Category::Expression {
            return;
        }
        let mut write = |resolution: ryo_language::NameText<'static>,
                         kind: ryo_language::NameText<'static>| {
            rows.write(ryo_language::ExpressionTypeRow {
                id: self.nodes.node_cell(file, id),
                resolution: self.spelling.fixed_word(words, memo, resolution),
                type_: self.spelling.fixed_word(words, memo, kind),
                file: file.file,
                span: self.nodes.span_at(file, id),
            });
        };
        let name = crate::domain::expression_types::constants::name;
        let (label, none) = (
            ryo_language::NameText::from,
            ryo_language::NameText::from(super::constants::NO_TYPE),
        );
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
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: ryo_language::CellWord,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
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
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        types: &[Resolution],
        words: &mut ryo_language::Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionTypeWriter.expression_type_rows)
            )));
        for (place, found) in types.iter().enumerate() {
            let place = ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX));
            let id = self.nodes.table_id(syntax.tree.segments, place);
            self.type_rows(syntax, words, memo, id, found, rows);
        }

        self.instruments.leave(mark, &[]);
    }
}
