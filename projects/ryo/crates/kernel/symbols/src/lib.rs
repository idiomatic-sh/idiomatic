#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

mod history;
pub mod intern;
pub mod lookup;

pub use intern::interface::{Dictionaries, Intern};
pub use intern::service::{DictionaryFactory, freeze};
pub use intern::types::Dictionary;
pub use lookup::interface::Lookup;
pub use lookup::types::{BodyMatch, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
