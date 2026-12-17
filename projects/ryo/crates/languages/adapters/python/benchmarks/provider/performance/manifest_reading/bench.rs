//! Read each manifest through the linked provider and check its independently expected relation.
use crate::Workload;
use divan::Bencher;
use ryo_language::Relation;

use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

/// Measure the complete project reader for each input format. All readers that
/// claim a shared path such as pyproject.toml participate in that workload.
#[divan::bench(args = ["pep621","pip","pipenv","poetry","uv"])]
fn declarations(bencher: Bencher<'_, '_>, format: &str) {
    let (path, text) = match format {
        "pep621" => (
            "pyproject.toml",
            "[project]\nname = \"demo\"\ndependencies = [\"requests>=2\"]\n",
        ),
        "pip" => ("requirements.txt", "requests>=2\n"),
        "pipenv" => ("Pipfile", "[packages]\nrequests = \">=2\"\n"),
        "poetry" => (
            "pyproject.toml",
            "[tool.poetry]\nname = \"demo\"\n[tool.poetry.dependencies]\nrequests = \">=2\"\n",
        ),
        _ => {
            assert_eq!(format, "uv", "unknown manifest format");
            (
                "pyproject.toml",
                "[project]\nname = \"demo\"\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\n",
            )
        }
    };
    let mut manifests = vec![manifest(path, text)];
    let wanted = if format == "uv" {
        manifests.insert(
            0,
            manifest("packages/lib/pyproject.toml", "[project]\nname = \"lib\"\n"),
        );
        Relation::WorkspaceMember
    } else {
        Relation::PackageDependency
    };
    crate::link_provider(Workload::Manifest(bencher, manifests, wanted));
}

/// Supply one named manifest to the project reader.
fn manifest(path: &str, text: &str) -> ManifestFile {
    ManifestFile {
        path: FilePath::from(path.to_owned()),
        text: ManifestText::from(text.to_owned()),
    }
}
