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
    let crate::table::schema::ShapeStorage::Indexed(backing) =
        crate::table::schema::storage(&shape)
    else {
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
