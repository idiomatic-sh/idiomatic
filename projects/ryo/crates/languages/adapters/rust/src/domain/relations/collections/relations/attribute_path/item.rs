//! The `attribute_path` relation of the language: every path an attribute writes, a meta's path or a path written in an attribute's
//! token tree, as the name it is written as.

use crate::domain::attribute_paths::interface::AttributePathsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::{AttributePath, AttributePathRow, Dictionary, FillItem, Rows};

/// The reader implementing the `attribute_path` relation's rows.
pub(crate) struct AttributePathItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> AttributePathItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: AttributePathsServicePort> FillItem
    for AttributePathItem<I, W>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = AttributePath;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<AttributePathRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(AttributePathItem.fill)
            )),
            &[],
            || {
                self.writer.attribute_path_rows(file.into(), words, rows);
            },
        );
    }
}
