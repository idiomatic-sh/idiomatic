//! The `entry` relation of the language: every module a `go.mod` requires, keyed by its path as Go reads it, with its version as
//! its value, decoded, and its spelling as its text. A line of
//! a `require` block is counted among the block's requirements, and a `require` line of its own among the file's. A go source has no
//! keys and writes no entry.

use crate::domain::file_view::interface::FileViewServicePort;

use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use crate::domain::syntax::service::{node_cell, span_of, written};
use ryo_language::FillItem;
use ryo_language::{Entry, Flag, Integer, NameText, RelationsItem, Symbol, ValueKind};

/// The reader the `parse` contract hands the `entry` relation to, which reads its rows from a file's tree.
pub(super) struct EntryItem<L, I, V, R> {
    /// Reader selected for the file worker.
    lines: L,
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
    /// Bound domain reader.
    reader: R,
}
impl<L, I, V, R> EntryItem<L, I, V, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, lines: L, views: V, reader: R) -> Self {
        Self {
            lines,
            instruments,
            views,
            reader,
        }
    }
}

impl<
    L: ModuleLinesServicePort,
    I: ryo_language::Instruments,
    V: FileViewServicePort<I> + Send + Sync + 'static,
    R: GoNamesServicePort + Send + Sync + 'static,
> FillItem for EntryItem<L, I, V, R>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a>;
    type Relation = Entry;
    ryo_language::fills! {
        method EntryItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::EntryRow>,
        ) {
            /// One row of the relation.
            type Row = <Entry as RelationsItem>::Row;
            let tree = file.tree;
            let words = self.views.words(words, file.scratch);
            for line in self.lines.requirements(&tree) {
                let key = self.reader.named(
                    &words,
                    NameText::from(self.lines.word_text(&tree, line.path).0.as_ref()),
                );
                let version = line.version.map_or(Symbol::NO_SYMBOL, |ver| {
                    self.reader.named(
                        &words,
                        NameText::from(self.lines.word_text(&tree, ver).0.as_ref()),
                    )
                });
                let spelled = line.version.map_or(Symbol::NO_SYMBOL, |ver| {
                    self.reader.named(&words, NameText::from(written(&tree, ver).0))
                });
                rows.write(Row {
                    decoded: version,
                    key,
                    kind: ValueKind::String,
                    occurrence: node_cell(&tree, line.path),
                    ordinal: line.ordinal,
                    owner: node_cell(&tree, line.owner),
                    file: tree.file,
                    span: span_of(&tree, line.path),
                    text: spelled,
                    boolean: Flag::Lowered,
                    integer: Integer::from(0),
                    float: Symbol::NO_SYMBOL,
                    datetime: Symbol::NO_SYMBOL,
                    radix: Integer::from(0),
                });
            }
        }
    }
}
