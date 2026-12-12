use crate::table::service as table;
use crate::{CellKind, ColumnNumber, Shape, ShapeColumn};

#[test]
fn a_shape_is_send_and_sync() {
    const fn shared<T>()
    where
        T: Send + Sync,
    {
    }
    const { shared::<Shape>() }
}

#[test]
fn a_cloned_shape_shares_its_columns() {
    let columns: Vec<_> = (0_u32..200)
        .map(|i| ShapeColumn {
            name: format!("column{i}").into(),
            kind: CellKind::Number,
        })
        .collect();
    let prepared = columns.as_ptr();
    let shape = Shape::from(columns);
    assert_eq!(
        table::columns(&shape).as_ptr(),
        prepared,
        "adopt the prepared column array"
    );
    let clone = shape.clone();
    assert!(
        std::ptr::eq(table::columns(&shape), table::columns(&clone)),
        "clones share the full slice"
    );
    assert_eq!(
        table::column_number(&clone, table::name_literal(b"column199")),
        Ok(ColumnNumber::from(199)),
        "last ordinal"
    );
}

#[test]
fn a_wide_shape_keeps_first_match_across_shared_lookups() {
    let declarations = || {
        (0_u32..256)
            .map(|ordinal| ShapeColumn {
                name: match ordinal {
                    0 | 200 => String::new(),
                    3 | 254 => "get_é_id".to_owned(),
                    253 => "get_e\u{301}_id".to_owned(),
                    _ => format!("get_{ordinal}_id"),
                }
                .into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>()
    };
    let shape = Shape::from(declarations());
    let other = Shape::from(declarations());
    let representation = format!("{shape:?}");
    let error = crate::TableError::NoSuchColumn {
        name: "not present".to_owned().into(),
        shape: other.clone(),
    };
    assert_eq!(
        table::column_number(&shape, "not present".into()),
        Err(error.clone())
    );
    let crate::table::schema::ShapeStorage::Indexed(backing) = shape.as_ref() else {
        panic!("wide shape must admit indexing")
    };
    assert!(
        backing.ordered.get().is_none(),
        "one miss must not build an index"
    );
    std::thread::scope(|scope| {
        for _reader in 0_u8..4 {
            let reference = &shape;
            let _reader_thread = scope.spawn(move || {
                for _repeat in 0_u8..32 {
                    for (name, expected) in [
                        ("", 0),
                        ("get_é_id", 3),
                        ("get_e\u{301}_id", 253),
                        ("get_255_id", 255),
                    ] {
                        assert_eq!(
                            table::column_number(reference, name.into()),
                            Ok(ColumnNumber::from(expected))
                        );
                    }
                }
            });
        }
    });
    assert_eq!(
        backing.ordered.get().map(|order| order.len()),
        Some(256),
        "the readers shared one complete index"
    );
    assert_eq!(shape, other);
    assert_eq!(format!("{shape:?}"), representation);
    assert_eq!(
        table::column_number(&shape, "not present".into()),
        Err(error)
    );
    assert_eq!(table::columns(&shape), declarations().as_slice());
}

#[test]
fn a_power_of_two_width_charges_one_more_comparison_per_indexed_lookup() {
    use std::sync::atomic::Ordering;
    for (width, comparisons) in [(255_usize, 8_usize), (256, 9), (257, 9)] {
        let shape = Shape::from(
            (0..width)
                .map(|index| ShapeColumn {
                    name: index.to_string().into(),
                    kind: CellKind::Number,
                })
                .collect::<Vec<_>>(),
        );
        let super::schema::ShapeStorage::Indexed(backing) = shape.as_ref() else {
            panic!("wide schema must be indexable")
        };
        let budget = width * comparisons;
        assert_eq!(backing.remaining_scan_cost.load(Ordering::Relaxed), budget);
        assert_eq!(
            table::column_number(&shape, "missing".into()),
            Err(crate::TableError::NoSuchColumn {
                name: "missing".to_owned().into(),
                shape: shape.clone()
            })
        );
        assert_eq!(
            backing.remaining_scan_cost.load(Ordering::Relaxed),
            budget - (width - comparisons)
        );
    }
}

#[test]
fn only_indexable_widths_with_a_representable_construction_cost_get_a_budget() {
    let index_cost = |width: super::types::Count| super::schema::IndexBudget::from(width).cost;
    let minimum = super::constants::INDEXABLE_WIDTH;
    assert_eq!(index_cost((minimum - 1).into()), None);
    assert_eq!(index_cost(minimum.into()), Some((minimum * 8).into()));
    assert_eq!(index_cost(usize::MAX.into()), None);
    assert_eq!(index_cost((usize::MAX / 2).into()), None);
}
