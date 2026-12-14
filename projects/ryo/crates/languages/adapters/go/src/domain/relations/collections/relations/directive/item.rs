//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::{Constraints as _, WriteDirectives as _};
use crate::domain::constraints::service::ConstraintsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;

use ryo_language::Directive;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(super) struct DirectiveItem<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I> DirectiveItem<I> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> FillItem for DirectiveItem<I> {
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
            let words = FileViewService.words(words, file.scratch);
            ConstraintsService.writer(&self.instruments).directive_rows(&file.tree, &words, rows);
        }
    }
}
