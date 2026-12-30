//! Synthetic architecture package definitions and 32-module workspace fixtures for DHAT allocation checks.

use std::fmt::Write as _;

use tastemaker_core::outbound::packages::fixtures::fake::PackagesFake;
use tastemaker_core::outbound::repository::fixtures::fake::RepositoryFake;
use tastemaker_values::domain::files::types::FileText;
use tastemaker_values::domain::paths::types::RepoPath;

/// Number of modules materialized in the synthetic workspace.
pub(crate) const MODULE_COUNT: usize = 32_usize;

/// Package manifest for the synthetic architecture package `p`.
const PACKAGE_MANIFEST: &str = "name = \"p\"\n";

/// Real hosted-relation RyoQL rule querying `tastemaker.placed` in memory without filesystem variance.
const PLACED_AUDIT_RULE: &str = r##"description = "Audits placed README files under legacy numbered modules."
why = "Exercises real RyoQL evaluation over hosted placement relations deterministically."
query = '''
let found = select path from "tastemaker.placed" where template = "readme" and glob_any(path, "src/mod_0*/README.md");
emit found subject "path" key("path");
'''

[diagnostic]
primary = "path"
message = "legacy numbered module README"
help = "Migrate the legacy module."

[[scenarios]]
id = "modern-module-allowed"
scenario = "A non-legacy module README is not reported."
given.files."tastemaker.toml" = '''
workspace = { name = "scenario", dependencies = [{ package = "p", path = "/p" }] }
closed = false
rules = [{ rule = "p/placed-audit", include = ["**"] }]
specs = [{ spec = "p/part", include = ["src/{module}"] }]
'''
given.files."src/alpha/errors.txt" = "errors\n"
given.files."src/alpha/README.md" = "# Module\n"

[[scenarios]]
id = "legacy-module-reported"
scenario = "A legacy numbered module README is reported."
given.files."tastemaker.toml" = '''
workspace = { name = "scenario", dependencies = [{ package = "p", path = "/p" }] }
closed = false
rules = [{ rule = "p/placed-audit", include = ["**"] }]
specs = [{ spec = "p/part", include = ["src/{module}"] }]
'''
given.files."src/mod_01/errors.txt" = "errors\n"
given.files."src/mod_01/README.md" = "# Module\n"
then.findings = [{ path = "src/mod_01/README.md" }]
"##;

/// Real spec closing each module directory and placing two required templates.
const PART_SPEC: &str = r##"description = "A closed module holding errors and readme files."
why = "Every module follows one closed layout."
templates = [
  { template = "errors", file = "errors.txt", description = "Module error catalog." },
  { template = "readme", file = "README.md", description = "Module summary." },
]

[[scenarios]]
id = "complete-module"
scenario = "A module with its placed files has no finding."
given.at = "src/alpha"
given.files."src/alpha/errors.txt" = "errors\n"
given.files."src/alpha/README.md" = "# Module\n"

[[scenarios]]
id = "module-with-stray-file"
scenario = "A module with an unplaced file reports closed violation."
given.at = "src/alpha"
given.files."src/alpha/errors.txt" = "errors\n"
given.files."src/alpha/README.md" = "# Module\n"
given.files."src/alpha/stray.txt" = "stray\n"
then.findings = [{ rule = "#closed", path = "src/alpha/stray.txt" }]
"##;

/// Template for `errors.txt`.
const ERRORS_TEMPLATE: &str = r#"description = "The module error file."
why = "Each module declares its errors."
match = "text"
content = "errors\n"

[[scenarios]]
id = "errors-present"
scenario = "A matching errors file has no finding."
given.file = "errors.txt"
given.files."errors.txt" = "errors\n"

[[scenarios]]
id = "errors-missing"
scenario = "A missing errors file is reported."
given.file = "errors.txt"
then.findings = [{ rule = "errors#count", path = "." }]
"#;

/// Template for `README.md`.
const README_TEMPLATE: &str = r##"description = "The module README."
why = "Each module carries a standard header."
match = "text"
content = "# Module\n"

[[scenarios]]
id = "readme-present"
scenario = "A matching README has no finding."
given.file = "README.md"
given.files."README.md" = "# Module\n"

[[scenarios]]
id = "readme-departs"
scenario = "A README with different text is reported."
given.file = "README.md"
given.files."README.md" = "# Other\n"
then.findings = [{ rule = "readme#template", path = "README.md" }]
"##;

/// Workspace manifest placing `p/placed-audit` and `p/part` across all `src/{module}` directories.
const WORKSPACE_MANIFEST: &str = r#"workspace = { name = "alloc-bench", dependencies = [{ package = "p", path = "p" }] }
closed = false
rules = [{ rule = "p/placed-audit", include = ["**"] }]
specs = [{ spec = "p/part", include = ["src/{module}"] }]
"#;

/// Pinned lockfile matching `WORKSPACE_MANIFEST` so `check` runs with `Fixing::Report` and no lock rewrite.
const WORKSPACE_LOCK: &str = r#"version = 1
dependencies = ["p"]

[packages.p]
path = "p"

[packages.p.rules]
placed-audit = "0.1.0"

[packages.p.specs]
part = "0.1.0"
"#;

/// Builds the synthetic `p` package containing real rules, specs, and templates.
pub(crate) fn build_package() -> PackagesFake {
    PackagesFake::of(
        "p",
        &[
            ("package.toml", PACKAGE_MANIFEST),
            ("rules/placed-audit/0.1.0/rule.toml", PLACED_AUDIT_RULE),
            ("specs/part/0.1.0/spec.toml", PART_SPEC),
            (
                "specs/part/0.1.0/templates/errors/template.toml",
                ERRORS_TEMPLATE,
            ),
            (
                "specs/part/0.1.0/templates/readme/template.toml",
                README_TEMPLATE,
            ),
        ],
    )
}

/// Builds the deterministic 32-module in-memory workspace repository.
pub(crate) fn build_repository() -> RepositoryFake {
    let repo = RepositoryFake::of(&[
        ("tastemaker.toml", WORKSPACE_MANIFEST),
        ("tastemaker.lock", WORKSPACE_LOCK),
    ]);
    let mut files = repo
        .files
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut path_buf = String::new();
    for idx in 0_usize..MODULE_COUNT {
        if idx % 8_usize != 0_usize {
            path_buf.clear();
            write!(path_buf, "src/mod_{idx:02}/errors.txt")
                .expect("format module errors path into String");
            drop(files.insert(
                RepoPath(path_buf.as_str().into()),
                FileText("errors\n".into()),
            ));
        }
        path_buf.clear();
        write!(path_buf, "src/mod_{idx:02}/README.md")
            .expect("format module readme path into String");
        let readme_text = if idx % 8_usize == 3_usize {
            "# Drifted\n"
        } else {
            "# Module\n"
        };
        drop(files.insert(
            RepoPath(path_buf.as_str().into()),
            FileText(readme_text.into()),
        ));
        if idx % 4_usize == 0_usize {
            path_buf.clear();
            write!(path_buf, "src/mod_{idx:02}/stray.txt")
                .expect("format module stray path into String");
            drop(files.insert(
                RepoPath(path_buf.as_str().into()),
                FileText("stray\n".into()),
            ));
        }
    }
    drop(files);
    repo
}
