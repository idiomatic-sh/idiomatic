//! Storage for untouched tree columns and source offsets remains lazy.
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn fresh_file_and_cursor_defer_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::fresh_file_and_cursor_defer_storage"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let workers = crate::trees(Off);
    for n in [256_u32, 1024] {
        let before = crate::blocks();
        let retained = crate::live_bytes();
        for _ in 0..n {
            let _pair = std::hint::black_box((workers.empty(), workers.locate()));
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
