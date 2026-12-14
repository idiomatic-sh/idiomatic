//! The `directive` relation of the language: every build constraint line of a file's header, `//go:build` and `// +build`, by its kind
//! and its expression, as `go/build` reads them.

use crate::domain::constraints::interface::ConstraintsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

use ryo_language::Directive;
use ryo_language::FillItem;

/// The reader the `parse` contract hands the `directive` relation to, which reads its rows from a file's tree.
pub(super) struct DirectiveItem<I, V, C> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Header reader selected by the worker.
    constraints: C,
}
impl<I, V, C> DirectiveItem<I, V, C> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V, constraints: C) -> Self {
        Self {
            instruments,
            views,
            constraints,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort<I> + Send + Sync + 'static,
    C: ConstraintsServicePort + Send + Sync + 'static,
> FillItem for DirectiveItem<I, V, C>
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
            for row in self.constraints.directive_rows(&file.tree, &words) { rows.write(row); }
        }
    }
}
