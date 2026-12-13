//! Reader contracts used by the Markdown relation collection.

use crate::domain::file_view::interface::FileView;
use crate::domain::model::interface::Model;
use crate::domain::walked_model::interface::WalkedModel;
use crate::domain::walked_prose::interface::WalkedProse;
use ryo_language::DiagnosticRows;

/// Typed readers bound to a Markdown relation dispatcher.
pub(crate) trait ReadFile {
    /// Reads syntax and constructs row cells.
    type View: FileView;
    /// Computes and queries the document's sections.
    type Sections: WalkedModel;
    /// Visits scope relationships.
    type Scopes: Model;
    /// Writes text and definition rows.
    type Prose: WalkedProse;
    /// Writes parser diagnostics.
    type Diagnostics: DiagnosticRows;

    /// Syntax operations.
    fn view(&self) -> &Self::View;
    /// Lazy section model.
    fn sections(&self) -> &Self::Sections;
    /// Scope reader.
    fn scopes(&self) -> &Self::Scopes;
    /// Text readers.
    fn prose(&self) -> &Self::Prose;
    /// Parser diagnostics.
    fn diagnostics(&self) -> &Self::Diagnostics;
}
