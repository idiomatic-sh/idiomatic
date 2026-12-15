//! Binding the complete marking graph has no heap cost.
use dhat::Profiler;
use instrumentation::Off;

#[test]
fn bind_marking_passes_without_allocating() {
    if !crate::isolated(concat!(
        module_path!(),
        "::bind_marking_passes_without_allocating"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let initial = crate::blocks();
    let retained = crate::live_bytes();
    let calibration = std::hint::black_box(Box::new(42_u64));
    assert!(crate::blocks() > initial);
    drop(calibration);
    let before = crate::blocks();
    assert_eq!(crate::live_bytes(), retained);
    for n in [256_u32, 1024] {
        for _ in 0..n {
            let _passes =
                std::hint::black_box(ryo_plan::factory::new(std::hint::black_box(Off)).passes());
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
