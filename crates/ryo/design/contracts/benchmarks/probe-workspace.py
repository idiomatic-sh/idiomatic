"""Register the benchmark consumer in its generated workspace after running stub-workspace.py."""
from pathlib import Path
import runpy
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
PACKAGE = "benchmark-consumer"


def register(out):
    sys.path.insert(0, str(HERE.parent / "checks"))
    generator = runpy.run_path(str(HERE.parent / "checks/stub-workspace.py"))
    directory = out / PACKAGE
    directory.mkdir(exist_ok=True)
    workspace = out / "Cargo.toml"
    original = workspace.read_text()
    member = f'    "{PACKAGE}",'
    if member not in original.splitlines():
        workspace.write_text(original.replace("members = [", "members = [\n" + member, 1))
    (directory / "src").mkdir(exist_ok=True)
    manifest = ['[package]', f'name = "{PACKAGE}"', 'version = "0.0.0"', 'edition = "2024"', '[dependencies]']
    from sheet_lines import line_value
    imports = line_value((HERE / "sheet.md").read_text(), "IMPORTS")
    neutral_dependency = "instrumentation = " + generator["EXTERNAL"]["instrumentation"]
    for item in map(str.strip, imports.split(",")):
        if item == "instrumentation":
            manifest.append(neutral_dependency)
            continue
        name = "idiomatic-sh-ryo-" + item
        manifest.append(f'{name} = {{ path = "../{name}" }}')
    listing = (HERE / "api.txt").read_text().splitlines()
    # The listing uses the same opaque-type and body-free conventions as the product listings.
    bodies = {
        "pub struct LoadAverage": "pub struct LoadAverage(f64);",
        "impl From<f64> for LoadAverage": "impl From<f64> for LoadAverage { fn from(n: f64) -> Self { Self(n) } }",
        "impl From<LoadAverage> for f64": "impl From<LoadAverage> for f64 { fn from(n: LoadAverage) -> Self { n.0 } }",
        "pub fn load() -> LoadReading": "pub fn load() -> LoadReading { unimplemented!() }",
    }
    scalars = {"LoadAverage": "f64", "ExitCode": "i32", "AllocationCount": "u64", "RequestedBytes": "u128",
               "Instructions": "u64", "ResidentBytes": "u64"}
    for name, scalar in scalars.items():
        bodies[f"pub struct {name}"] = f"pub struct {name}({scalar});"
        for source, target, result in [(scalar, name, "Self(n)"), (name, scalar, "n.0")]:
            key = f"impl From<{source}> for {target}"
            bodies[key] = f"{key} {{ fn from(n: {source}) -> Self {{ {result} }} }}"
    for name in ("ProviderSetting", "ReportTitle"):
        bodies[f"pub struct {name}"] = f"pub struct {name}(Box<str>);"
        for source, target, result in [("String", name, "Self(n.into_boxed_str())"), (name, "String", "n.0.into()")]:
            key = f"impl From<{source}> for {target}"
            bodies[key] = f"{key} {{ fn from(n: {source}) -> Self {{ {result} }} }}"
        key = f"impl AsRef<str> for {name}"
        bodies[key] = f"{key} {{ fn as_ref(&self) -> &str {{ &self.0 }} }}"
    for name, scalar in [("AllocationCount", "u64"), ("RequestedBytes", "u128")]:
        key = f"impl From<&{name}> for {scalar}"
        bodies[key] = f"{key} {{ fn from(n: &{name}) -> Self {{ n.0 }} }}"
    bodies.update({
        "impl<'a> From<WorkerCommand<'a>> for &'a str":
            "impl<'a> From<WorkerCommand<'a>> for &'a str { fn from(n: WorkerCommand<'a>) -> Self { n.0 } }",
        "pub struct SortedFindings": "pub struct SortedFindings;",
        "pub struct ExpectedExits": "pub struct ExpectedExits;",
        "pub struct WorkerCommand<'a>": "pub struct WorkerCommand<'a>(&'a str);",
        "impl<'a> From<&'a str> for WorkerCommand<'a>":
            "impl<'a> From<&'a str> for WorkerCommand<'a> { fn from(s: &'a str) -> Self { Self(s) } }",
        "impl std::fmt::Display for ProviderError":
            "impl std::fmt::Display for ProviderError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) "
            "-> std::fmt::Result { match self { Self::Link(e) => e.fmt(f), Self::Unsupported(v) => "
            'write!(f, "unsupported provider settings {}", v.as_ref()) } } }',
        "impl From<ryo::linter::FixedNamesError> for ProviderError":
            "impl From<ryo::linter::FixedNamesError> for ProviderError { fn from(e: ryo::linter::FixedNamesError) "
            "-> Self { Self::Link(e) } }",
    })
    # Keep the package boundary real: the integration target depends on four separate stub libraries.
    packages = {"profile_tools": [], "ryo_lint_images": [], "benchmark_contracts": [], "benchmark": []}
    section = None
    for line in listing:
        if line in ("# tools/profile_tools", "# lint_images"):
            section = "profile_tools" if line.endswith("profile_tools") else "ryo_lint_images"
        elif line.startswith("# tools/benchmark_contracts "):
            section = "benchmark_contracts"
        elif line.startswith("# tools/benchmark application::"):
            section = "benchmark"
        if line.startswith("fn "):
            continue  # Private helpers have no cross-package stub.
        if section is None or line.startswith("#") and not line.startswith("#["):
            continue
        if line.strip().endswith(";") and not line.startswith("pub struct"):
            line = line[:-1] + " { unimplemented!() }"
            if "fn tracing(self)" in line:
                line = line.replace("unimplemented!()", "let _ = self.0; unimplemented!()")
        packages[section].append(bodies.get(line, line))
    for name, declarations in packages.items():
        package = directory / name
        (package / "src").mkdir(parents=True, exist_ok=True)
        crate_name = {"profile_tools": "idiomatic-sh-profile-tools", "benchmark": "idiomatic-sh-benchmark",
                      "benchmark_contracts": "idiomatic-sh-benchmark-contracts", "ryo_lint_images": "ryo-lint-images"}[name]
        header = ['[package]', f'name = "{crate_name}"', 'version = "0.0.0"', 'edition = "2024"',
                  '[lib]', f'name = "{name}"', '[dependencies]']
        prelude = []
        if name == "profile_tools":
            prelude.append("use std::{ffi::OsString, io, path::Path, time::Duration};")
        elif name == "ryo_lint_images":
            header.extend(['idiomatic-sh-ryo-sdk = { path = "../../idiomatic-sh-ryo-sdk" }',
                           neutral_dependency])
        elif name == "benchmark_contracts":
            prelude.extend(["use std::time::Duration;", "#[derive(Clone, Debug)] pub struct ResourceObservation;",
                            "#[derive(Clone, Debug)] pub struct RunReport;"])
        else:
            header.append('ryo = { package = "idiomatic-sh-ryo-sdk", path = "../../idiomatic-sh-ryo-sdk" }')
            prelude.extend(["use std::path::Path;", "pub enum WorkerTracing { Disabled, Chrome, JsonLines }"])
        manifest.append(f'{name} = {{ package = "{crate_name}", path = "{name}" }}')
        (package / "Cargo.toml").write_text("\n".join(header) + "\n")
        source = "\n".join(prelude + declarations)
        if name == "benchmark_contracts":
            source = source.replace("#[derive(Clone, Debug)] pub struct RunReport;",
                                    "use crate::domain::reports::types::RunReport;")
            source = ("pub mod domain { pub mod reports { pub mod types { "
                      "#[derive(Clone, Debug)] pub struct RunReport; } } pub mod measurements { pub mod types {\n"
                      + source + "\n} } }")
        elif name == "benchmark":
            registration, worker = "\n".join(declarations).split("/// Borrows the first argument", 1)
            source = ("pub mod application { pub mod check_profile { pub mod service { use std::path::Path;\n"
                      + registration + "\n} } }\npub mod domain { pub mod command_line { pub mod types {\n"
                      + prelude[1] + "\npub mod worker_command { pub mod value { use super::super::WorkerTracing;\n"
                      + "/// Borrows the first argument" + worker + "\n} } } } }")
        (package / "src/lib.rs").write_text(source + "\n")
    (directory / "Cargo.toml").write_text("\n".join(manifest) + "\n")
    private = """//! The worker borrows its argument through its public conversion.
//! ```compile_fail,E0616
//! use benchmark_consumer::benchmark::domain::command_line::types::worker_command::value::WorkerCommand;
//! let command = WorkerCommand::from("run-ryo");
//! let _ = command.0;
//! ```
//! Only collect owns its summarization helper.
//! ```compile_fail,E0425
//! let _ = benchmark_consumer::profile_tools::summarize;
//! ```
"""
    (directory / "src/lib.rs").write_text(private + "".join(f"pub use {name};\n" for name in packages))
    crate = SimpleNamespace(pkg=PACKAGE, folder="benchmarks")
    generator["write_fit"](crate, str(directory), generator["fit_text"](crate, HERE.parent))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: probe-workspace.py GENERATED_WORKSPACE")
    register(Path(sys.argv[1]).resolve(strict=True))
