//! The `attribute_path` relation of the language: every path an attribute writes, a meta's path or a path written in an attribute's
//! token tree, as the name it is written as.

use crate::domain::attribute_paths::interface::AttributePaths;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{AttributePath, AttributePathRow, Dictionary, Rows};

/// The reader implementing the `attribute_path` relation's rows.
pub(crate) struct AttributePathItem;

impl RustFill for AttributePathItem {
    type Relation = AttributePath;
}

impl<
    I: ryo_language::Instruments,
    V: ReadFile,
    Attributes,
    Imports,
    Resolutions,
    Strings,
    Visibilities,
    Bindings,
    References,
    Scopes,
    Declarations,
    Numbers,
> RustFillRows<AttributePathItem>
    for FileViewService<
        I,
        V,
        crate::domain::file_view::types::RelationWriters<
            Attributes,
            Imports,
            Resolutions,
            Strings,
            Visibilities,
            Bindings,
            References,
            Scopes,
            Declarations,
            Numbers,
        >,
    >
where
    Attributes: AttributePaths,
{
    ryo_language::fills! {
        method AttributePathItem => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<AttributePathRow>,
        ) {
            view.writers.attribute_paths.attribute_path_rows(view.split(file), words, rows);
        }
    }
}
