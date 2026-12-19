//! The line index is reused when moving between files.
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::locate::interface::LocateServicePort as _;
use ryo_tree::locate::types::Place;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn same_size_file_reuses_the_line_index() {
    if !crate::isolated(concat!(
        module_path!(),
        "::same_size_file_reuses_the_line_index"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    for n in [256_u32, 1024] {
        let mut cursor = crate::trees(Off).locate();
        let data = "a\n".repeat(usize::try_from(n).unwrap());
        let bytes = data.as_bytes().into();
        let end = (2 * n).into();
        let expected = Place::At {
            line: (n + 1).into(),
            column: 1.into(),
        };
        assert_eq!(cursor.place_of(bytes, end), expected);
        let before = crate::blocks();
        let retained = crate::live_bytes();
        cursor.next_file();
        assert_eq!(cursor.place_of(bytes, end), expected);
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
