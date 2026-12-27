//! Restored unit tests for table completion (`name_kind`, `name_field`, `write_fields`, `write_notes`).
use super::fixtures;
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::types_test::author_fixture;

use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use crate::author::concepts::element_reads::service_test as element_reads;

use crate::author::concepts::element_reads::types::{ElementCompletion, Elements, Tree};
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{ByteSlice, Bytes};
use instrumentation::Off;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{NameText, Offset, Position};
use ryo_tree::tree_read::types::{FieldCode, KindBits};

fn write_notes(completing: &mut ElementCompletion<'_>, write: impl FnOnce(&Tree<'_>, &mut Bytes)) {
    let engine = completing.engine_mut();
    let mut notes = std::mem::replace(&mut engine.elements.0.engine.notes, Bytes::empty());
    let tree = Tree {
        elements: engine.elements,
        source: engine.source,
        file: engine.file,
    };
    write(&tree, &mut notes);
    engine.elements.0.engine.notes = notes;
}

fn write_fields(
    completing: &mut ElementCompletion<'_>,
    assign: impl Fn(&Tree<'_>, Position) -> FieldCode,
) {
    let engine = completing.engine_mut();
    let mut roles = std::mem::replace(
        &mut engine.elements.0.field,
        crate::author::concepts::element_reads::types::Numbers::empty(),
    );
    roles.values.clear();
    roles
        .values
        .resize(engine.elements.0.kind.values.len(), FieldCode::NO_FIELD);
    let tree = Tree {
        elements: engine.elements,
        source: engine.source,
        file: engine.file,
    };
    for at in author_fixture::reads()
        .positions(engine.elements)
        .chain(element_reads::expanded_positions(engine.elements))
    {
        if let Some(slot) = roles
            .values
            .get_mut(usize::try_from(u32::from(at)).unwrap_or(usize::MAX))
        {
            *slot = assign(&tree, at);
        }
    }
    engine.elements.0.field = roles;
}

#[test]
fn a_named_kind_is_found_by_its_number() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"fn"[..]);
    author_fixture::writer(Off).clear_elements(&mut elements);
    author_fixture::table().clear_symbols(&mut symbols);
    {
        let mut completing =
            fixtures::completion(&mut elements, &mut symbols, source, FileId::from(0_u32));
        fixtures::name_kind(
            &mut completing,
            KindBits::from(2_u16),
            NameText::from("name"),
        );
        fixtures::name_kind(
            &mut completing,
            KindBits::from(2_u16),
            NameText::from("name"),
        );
        fixtures::name_kind(
            &mut completing,
            KindBits::from(0_u16),
            NameText::from("root"),
        );
    }
    let names = element_reads::kind_names(&elements);
    assert!(
        names
            .get(2_usize)
            .copied()
            .is_some_and(|sym| sym != Symbol::NO_SYMBOL),
        "kind 2 receives a valid symbol"
    );
    assert_eq!(
        names.get(1_usize).copied(),
        Some(Symbol::NO_SYMBOL),
        "unnamed kind 1 stays NO_SYMBOL"
    );
    assert_eq!(
        author_fixture::names().derived_of(&symbols).as_ref(),
        b"nameroot",
        "kind names are deduplicated in derived storage"
    );
}

#[test]
fn completion_records_field_names_roles_and_notes() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"ab"[..]);
    {
        let mut builder = author_fixture::writer(Off).table_builder(
            crate::author::concepts::element_reads::types::TableStorage {
                elements: &mut elements,
                symbols: &mut symbols,
            },
            source,
        );
        author_fixture::writer(Off).enter_node(
            &mut builder,
            KindBits::from(1_u16),
            Offset::from(0_u32),
        );
        author_fixture::writer(Off).token(
            &mut builder,
            KindBits::from(2_u16),
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    }
    {
        let mut completing =
            fixtures::completion(&mut elements, &mut symbols, source, FileId::from(1_u32));
        fixtures::name_field(
            &mut completing,
            FieldCode::from(1_u16),
            NameText::from("body"),
        );
        write_fields(&mut completing, |_tree, at| {
            if u32::from(at) == 1_u32 {
                FieldCode::from(1_u16)
            } else {
                FieldCode::NO_FIELD
            }
        });
        write_notes(&mut completing, |_tree, notes| {
            notes.as_mut().extend_from_slice(b"note");
        });
    }
    assert_eq!(
        elements.0.field.values,
        vec![FieldCode::NO_FIELD, FieldCode::from(1_u16)],
        "assigned field codes are persisted"
    );
    assert_eq!(
        elements.0.engine.notes.as_ref(),
        b"note",
        "written notes are retained on the element table"
    );
}
