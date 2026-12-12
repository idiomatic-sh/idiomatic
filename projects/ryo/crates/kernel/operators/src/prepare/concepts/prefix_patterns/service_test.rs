//! Unit proofs for `prefix_patterns::service` edge chains, functional determination, and joins.
#![cfg(test)]

use super::service::{edges_source_chain, output_determines_all_regs};
use crate::prepare::concepts::prefix::types::{PrefixOutCol, PrefixPhysicalCol, PrefixReg};
use ryo_table::{CellKind, ColumnName, ColumnNumber, Shape, ShapeColumn};
use ryo_tree::Presence;

fn edges_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("parent")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("child")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("ordinal")),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("field")),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ])
}

#[test]
fn edges_chain_maps_physical_columns_and_child_determines_parent() {
    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut chain = edges_source_chain(1.into(), &cols, &edges_shape()).expect("edges chain");
    assert_eq!(chain.regs.len(), 2_usize);
    assert_eq!(chain.output_cols.len(), 5_usize);
    assert_eq!(chain.regs[1].must_have_parent, Presence::Present);
    assert_eq!(
        chain.output_cols[2],
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Ordinal)
    );
    assert_eq!(
        chain.output_cols[3],
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Field)
    );
    assert_eq!(output_determines_all_regs(&chain), Presence::Present);

    // Projecting only `child` still functionally determines `parent`.
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]);
    assert_eq!(output_determines_all_regs(&chain), Presence::Present);

    // Projecting only `parent` does NOT determine `child` (1-to-many fanout).
    chain.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]);
    assert_eq!(output_determines_all_regs(&chain), Presence::Absent);
}
