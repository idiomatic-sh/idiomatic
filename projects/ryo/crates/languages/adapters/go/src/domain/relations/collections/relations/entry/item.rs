//! The `entry` relation of the language: every module a `go.mod` requires, keyed by its path as Go reads it, with its version as
//! its value, decoded, and its spelling as its text. A line of
//! a `require` block is counted among the block's requirements, and a `require` line of its own among the file's. A go source has no
//! keys and writes no entry.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::modules::interface::Modules as _;
use crate::domain::modules::service::ModulesService;
use crate::domain::syntax::service::{kind_bits, node_cell, span_of, written};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    Entry, Flag, Integer, NO_SYMBOL, NameText, RelationsItem, TreeRead as _, ValueKind,
};

/// The reader the `parse` contract hands the `entry` relation to, which reads its rows from a file's tree.
pub(crate) struct EntryItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    EntryItem<I> => Entry, file('f, GoFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <Entry as RelationsItem>::Row;
        let tree = file.tree;
        let words = FileViewService.words(words, file.scratch);
        for &at in tree.table.ids_of_kind(kind_bits(Kind::Extra(Extra::ModLine))) {
            let Some(line) = ModulesService.required_at(&tree, at) else { continue };
            let key = GoNamesService.named(
                &words,
                NameText::from(ModulesService.word_text(&tree, line.path).0.as_ref()),
            );
            let version = line.version.map_or(NO_SYMBOL, |ver| {
                GoNamesService.named(
                    &words,
                    NameText::from(ModulesService.word_text(&tree, ver).0.as_ref()),
                )
            });
            let spelled = line.version.map_or(NO_SYMBOL, |ver| {
                GoNamesService.named(&words, NameText::from(written(&tree, ver).0))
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
                float: NO_SYMBOL,
                datetime: NO_SYMBOL,
                radix: Integer::from(0),
            });
        }
    }
}
