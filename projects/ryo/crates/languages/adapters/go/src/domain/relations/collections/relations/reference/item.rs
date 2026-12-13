//! The `reference` relation of the language: a name used where it is not declared, and a dotted name used, by the whole dotted text:
//! `a.b.c` is one reference, not also `a`. The names a declaration writes are no reference, and neither is the name after a dot or a
//! label. The key of a composite literal is a field or a variable, which the language cannot tell apart without types: its target is the
//! unknown value of an ambiguous key.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use crate::domain::slots::interface::Slots as _;
use crate::domain::slots::service::SlotsService;
use ryo_language::Reference;

/// The reader the `parse` contract hands the `reference` relation to, which reads its rows from a file's tree.
pub(crate) struct ReferenceItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ReferenceItem<I> => Reference, file('f, GoFile<'f, I>) |file, words, rows, kit| {
        let words = FileViewService.words(words, file.scratch);
        SlotsService::new(kit).reference_rows(&file.tree, &words, rows);
    }
}
