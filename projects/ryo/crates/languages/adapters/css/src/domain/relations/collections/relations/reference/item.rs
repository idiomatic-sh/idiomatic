//! The `reference` relation of the language: every `url(..)` outside an `@import` and an `@namespace`, by the path of the run it
//! points at (the adapter resolves the url the library decoded against the stylesheet's own path), owned by the declaration or rule it
//! is written in.

use crate::domain::file_view::types::CssFile;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_targets::interface::WalkedTargets as _;
use ryo_language::Reference;

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ReferenceItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ReferenceItem<I> => Reference, file('f, CssFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        readers.targets().reference_rows(file.syntax, words, rows);
    }
}
