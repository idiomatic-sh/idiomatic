//! Restored unit tests for table completion (`name_kind`, `name_field`, `write_fields`, `write_notes`).

use super::service::{completion, name_field, name_kind, write_fields, write_notes};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::element_reads::service::{clear_elements, kind_names};
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::names::interface::Names as _;
use crate::author::concepts::names::service::NamesService;
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_relations::{FileId, NO_SYMBOL};
use ryo_table::{NameText, Offset};
use ryo_tree::{FieldCode, KindBits};

#[test]
fn a_named_kind_is_found_by_its_number() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"fn"[..]);
    clear_elements(&mut elements);
    SymbolTableService.clear_symbols(&mut symbols);
    {
        let mut completing = completion(&mut elements, &mut symbols, source, FileId::from(0_u32));
        name_kind(
            &mut completing,
            KindBits::from(2_u16),
            NameText::from("name"),
        );
        name_kind(
            &mut completing,
            KindBits::from(2_u16),
            NameText::from("name"),
        );
        name_kind(
            &mut completing,
            KindBits::from(0_u16),
            NameText::from("root"),
        );
    }
    let names = kind_names(&elements);
    assert!(
        names
            .get(2_usize)
            .copied()
            .is_some_and(|sym| sym != NO_SYMBOL),
        "kind 2 receives a valid symbol"
    );
    assert_eq!(
        names.get(1_usize).copied(),
        Some(NO_SYMBOL),
        "unnamed kind 1 stays NO_SYMBOL"
    );
    assert_eq!(
        <&[u8]>::from(NamesService.derived_of(&symbols).as_slice()),
        b"nameroot",
        "kind names are deduplicated in derived storage"
    );
}

#[test]
fn completion_records_field_names_roles_and_notes() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"ab"[..]);
    {
        let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, source);
        BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
        BuildersService.token(
            &mut builder,
            KindBits::from(2_u16),
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        BuildersService.leave_node(&mut builder, Offset::from(2_u32));
    }
    {
        let mut completing = completion(&mut elements, &mut symbols, source, FileId::from(1_u32));
        name_field(
            &mut completing,
            FieldCode::from(1_u16),
            NameText::from("body"),
        );
        write_fields(&mut completing, |_tree, at| {
            if u32::from(at) == 1_u32 {
                FieldCode::from(1_u16)
            } else {
                ryo_tree::NO_FIELD
            }
        });
        write_notes(&mut completing, |_tree, notes| {
            notes.as_mut_vec().extend_from_slice(b"note");
        });
    }
    assert_eq!(
        elements.inner().field.values,
        vec![ryo_tree::NO_FIELD, FieldCode::from(1_u16)],
        "assigned field codes are persisted"
    );
    assert_eq!(
        <&[u8]>::from(elements.inner().engine.notes.as_slice()),
        b"note",
        "written notes are retained on the element table"
    );
}
