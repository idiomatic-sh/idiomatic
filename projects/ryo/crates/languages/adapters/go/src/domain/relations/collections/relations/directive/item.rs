//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::{Constraints as _, WriteDirectives as _};
use crate::domain::constraints::service::ConstraintsService;
use crate::domain::file_view::interface::FileViewServicePort;

use ryo_language::Directive;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(super) struct DirectiveItem<I, V> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
}
impl<I, V> DirectiveItem<I, V> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

impl<I: ryo_language::Instruments, V: FileViewServicePort<Instruments = I> + Send + Sync + 'static>
    FillItem for DirectiveItem<I, V>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Directive;
    ryo_language::fills! {
        method DirectiveItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::DirectiveRow>,
        ) {
            let words = self.views.words(words, file.scratch);
            ConstraintsService.writer(&self.instruments).directive_rows(&file.tree, &words, rows);
        }
    }
}
