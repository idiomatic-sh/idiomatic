//! Character columns, cache reuse, reset and event order.
use crate::recorder::PointLog;
use ryo_tree::locate::interface::LocateServicePort as _;
use ryo_tree::locate::types::*;
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn locate_conforms() {
    let mut locator = crate::trees(PointLog::default()).locate();
    let bytes = "é\nx".as_bytes().into();
    assert_eq!(locator.place_of(bytes, 5.into()), Place::Missing);
    assert_eq!(
        locator.place_of(bytes, 2.into()),
        Place::At {
            line: 1.into(),
            column: 2.into()
        }
    );
    assert_eq!(
        locator.place_of(bytes, 4.into()),
        Place::At {
            line: 2.into(),
            column: 2.into()
        }
    );
    locator.next_file();
    assert_eq!(
        locator.place_of(b"x".as_slice().into(), 1.into()),
        Place::At {
            line: 1.into(),
            column: 2.into()
        }
    );
}
#[test]
fn tree_enters_every_point() {
    let kit = PointLog::default();
    let mut locator = crate::trees(kit.clone()).locate();
    for input in ["a", "β"] {
        locator.next_file();
        let bytes = input.as_bytes().into();
        assert_ne!(locator.place_of(bytes, 0.into()), Place::Missing);
        assert_ne!(locator.place_of(bytes, 1.into()), Place::Missing);
    }
    let reset = "tree.locate.next_file";
    let fill = "tree.locate.line_starts";
    assert_eq!(
        *kit.0.lock().unwrap(),
        [(reset, true), (reset, false), (fill, true), (fill, false)].repeat(2)
    );
}
