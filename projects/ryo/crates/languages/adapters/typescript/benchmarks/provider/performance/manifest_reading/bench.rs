//! Parse each workspace manifest through the linked project.
use crate::Workload;
use divan::Bencher;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::{ManifestFile, ManifestText};
/// Measure each declared adapter using a representative input.
#[divan::bench(args=["npm","bun","pnpm","tsconfig"])]
fn declarations(bencher: Bencher<'_, '_>, reader: &str) {
    let (path, text) = match reader {
        "npm" => (
            "package.json",
            r#"{"name":"root","dependencies":{"lib":"^1.0.0"}}"#,
        ),
        "bun" => (
            "package.json",
            r#"{"name":"root","workspaces":["packages/*"],"packageManager":"bun@1.0.0"}"#,
        ),
        "pnpm" => ("pnpm-workspace.yaml", "packages: ['packages/*']"),
        _ => {
            assert_eq!(reader, "tsconfig", "unknown manifest reader");
            ("tsconfig.json", r#"{"compilerOptions":{"strict":true}}"#)
        }
    };
    let manifest = ManifestFile {
        path: FilePath::from(path.to_owned()),
        text: ManifestText::from(text.to_owned()),
    };
    crate::link_provider(Workload::Manifest(bencher, vec![manifest]));
}
