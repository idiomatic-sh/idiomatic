"""Register the benchmark consumer in its generated fix3 workspace after running stub-workspace.py."""
from pathlib import Path
import runpy
import sys
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
OUT = Path("/workspaces/idiomatic-check-target/fix3-benchmarks/out")
PACKAGE = "benchmark-consumer"


def register():
    sys.path.insert(0, str(HERE.parent / "checks"))
    generator = runpy.run_path(str(HERE.parent / "checks/stub-workspace.py"))
    directory = OUT / PACKAGE
    directory.mkdir(exist_ok=True)
    workspace = OUT / "Cargo.toml"
    original = workspace.read_text()
    member = f'    "{PACKAGE}",'
    if member not in original.splitlines():
        workspace.write_text(original.replace("members = [", "members = [\n" + member, 1))
    imports = next(line.removeprefix("IMPORTS: ") for line in (HERE / "sheet.md").read_text().splitlines()
                   if line.startswith("IMPORTS: "))
    (directory / "src").mkdir(exist_ok=True)
    manifest = ['[package]', f'name = "{PACKAGE}"', 'version = "0.0.0"', 'edition = "2024"', '[dependencies]']
    for item in imports.split(", "):
        name = "idiomatic-sh-ryo-" + item
        manifest.append(f'{name} = {{ path = "../{name}" }}')
    (directory / "Cargo.toml").write_text("\n".join(manifest) + "\n")
    listing = (HERE / "api.txt").read_text().splitlines()
    # The listing uses the same opaque-type and body-free conventions as the product listings.
    bodies = {
        "pub struct LoadAverage": "pub struct LoadAverage(f64);",
        "impl From<f64> for LoadAverage": "impl From<f64> for LoadAverage { fn from(n: f64) -> Self { Self(n) } }",
        "impl From<LoadAverage> for f64": "impl From<LoadAverage> for f64 { fn from(n: LoadAverage) -> Self { n.0 } }",
        "pub fn load() -> LoadReading": "pub fn load() -> LoadReading { unimplemented!() }",
        "pub fn observe_before(&CommandLine, Observer, &std::path::Path, Deadline) -> std::io::Result<Observation>":
            "pub fn observe_before(_: &CommandLine, _: Observer, _: &std::path::Path, _: Deadline) "
            "-> std::io::Result<Observation> { unimplemented!() }",
    }
    (directory / "src/lib.rs").write_text("\n".join(bodies.get(line, line) for line in listing
                                                  if not line.startswith("#")) + "\n")
    crate = SimpleNamespace(pkg=PACKAGE, folder="benchmarks")
    generator["write_fit"](crate, str(directory), (HERE / "fit.rs").read_text())


if __name__ == "__main__":
    register()
