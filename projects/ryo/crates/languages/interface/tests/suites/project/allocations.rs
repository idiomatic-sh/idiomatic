//! Project classification should only borrow manifest names and source paths.
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::author::concepts::files::interface::FilesServicePort as _;
use ryo_language::author::types::{ManifestName, PrimaryFileRole, SourcePath};

ryo_replay::allocation_cases! {
 fn project_manifest_classification_borrows_the_path() {
   measure();
 }
}
/// Measure allocations for project requests.
fn measure() {
    let _profiler = Profiler::builder().testing().build();
    let files = ryo_language::author::concepts::files::factory::new(Off);
    let name = ManifestName::literal(b"fixture.toml");
    let before = crate::blocks();
    let retained = crate::live_bytes();
    for (path, expected) in [
        ("pkg/fixture.toml", PrimaryFileRole::Configuration),
        ("pkg/src.lang", PrimaryFileRole::Source),
    ] {
        assert_eq!(
            files.primary_role_from_manifests(SourcePath::from(path), [name].into_iter()),
            expected
        );
    }
    assert_eq!(crate::blocks(), before);
    assert_eq!(crate::live_bytes(), retained);
}
