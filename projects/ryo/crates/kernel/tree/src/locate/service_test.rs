//! Byte offsets map to one-based character positions at UTF-8 and file boundaries.

#[test]
fn finding_columns_count_characters_and_accept_an_eof_span() {
    let mut locate = super::factory::new(instrumentation::Off);
    let bytes = "é\nx".as_bytes().into();
    assert_eq!(
        locate.place_of(bytes, 2.into()),
        Place::At {
            line: 1.into(),
            column: 2.into()
        }
    );
    assert_eq!(
        locate.place_of(bytes, 4.into()),
        Place::At {
            line: 2.into(),
            column: 2.into()
        }
    );
    assert_eq!(locate.place_of(bytes, 5.into()), Place::Missing);
}

#[test]
fn arbitrary_offset_order_and_file_changes_preserve_coordinates() {
    let mut locate = super::factory::new(instrumentation::Off);
    let bytes = "a\nb\nç\nd\ne".as_bytes();
    for (offset, line, column) in [
        (9, 5, 1),
        (0, 1, 1),
        (3, 2, 2),
        (8, 4, 2),
        (4, 3, 1),
        (6, 3, 2),
        (10, 5, 2),
        (2, 2, 1),
    ] {
        let expected = Place::At {
            line: line.into(),
            column: column.into(),
        };
        assert_eq!(locate.place_of(bytes.into(), offset.into()), expected);
    }
    locate.next_file();
    assert_eq!(
        locate.place_of(b"".as_slice().into(), 0.into()),
        Place::At {
            line: 1.into(),
            column: 1.into()
        }
    );
}

use crate::locate::{interface::LocateServicePort as _, types::*};
