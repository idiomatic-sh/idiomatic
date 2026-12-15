//! External readers must use the typed conversions for relation values.

use ryo_relations::{
    catalog::types::NameRef,
    terms::types::{ReasonName, Symbol, UnknownReason},
};

fn main() {
    let _ = NameRef::literal("file").0;
    let _ = ReasonName::literal("dynamic").0;
    let _ = UnknownReason::declared::<23>().0;
    let _ = Symbol::EMPTY_WORD.0;
}
