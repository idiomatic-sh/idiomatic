//! The `entry` relation of the language: every module a `go.mod` requires, keyed by its path as Go reads it, with its version as
//! its value, decoded, and its spelling as its text. A line of
//! a `require` block is counted among the block's requirements, and a `require` line of its own among the file's. A go source has no
//! keys and writes no entry.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::module_lines::interface::ModuleLinesServicePort;
use crate::domain::syntax::types::Text;
use ryo_language::Element;
use ryo_language::Entry;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::ValueKind;
/// The reader the `parse` contract hands the `entry` relation to, which reads its rows from a file's tree.
pub(super) struct EntryItem<I, L, R> {
    /// Reader selected for the file worker.
    lines: L,
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<L, I, R> EntryItem<I, L, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, lines: L, reader: R) -> Self {
        Self {
            lines,
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    EntryItem<I,L:ModuleLinesServicePort,R:GoNamesServicePort> => Entry, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Entry as RelationsItem>::Row;
            let tree = file.tree;
            let words = WalkWords::from((words,&mut *file.scratch));
            for line in owner.lines.requirements(&tree) {
                let key = owner.reader.named(
                    &words,
                    NameText::from(owner.lines.word_text(&tree, line.path).0.as_ref()),
                );
                let version = line.version.map_or(Symbol::NO_SYMBOL, |ver| {
                    owner.reader.named(
                        &words,
                        NameText::from(owner.lines.word_text(&tree, ver).0.as_ref()),
                    )
                });
                let spelled = line.version.map_or(Symbol::NO_SYMBOL, |ver| {
                    owner.reader.named(&words, NameText::from(Text::from((tree.table,tree.source,ver)).0))
                });
                rows.write(Row {
                    decoded: version,
                    key,
                    kind: ValueKind::String,
                    occurrence: owner.reader.node(&tree, line.path),
                    ordinal: line.ordinal,
                    owner: owner.reader.node(&tree, line.owner),
                    file: tree.file,
                    span: Element::from((tree.table,line.path)).span,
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
