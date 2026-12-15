//! Binding the selected operators collaborators has no heap cost.
use dhat::Profiler;
use instrumentation::Off;

#[test]
fn bind_operators_without_allocating() {
    if !crate::isolated(concat!(
        module_path!(),
        "::bind_operators_without_allocating"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let initial = crate::blocks();
    let retained = crate::live_bytes();
    let calibration = std::hint::black_box(Box::new(42_u64));
    assert!(crate::blocks() > initial);
    drop(calibration);
    let arguments = ryo_plan::factory::new(Off).arguments();
    let parsers = ryo_plan::factory::new((arguments.clone(), Off)).parsers();
    let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), Off)).text_ops();
    let before = crate::blocks();
    assert_eq!(crate::live_bytes(), retained);
    for n in [256_u32, 1024] {
        for _ in 0..n {
            let _service = std::hint::black_box(
                ryo_plan::factory::new((arguments.clone(), parsers.clone(), text.clone(), Off))
                    .operator_calls(),
            );
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
