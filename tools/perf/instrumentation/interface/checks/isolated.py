"""Run the packaged tool, its signed API and an independent Cargo client without repository access."""
import argparse
import difflib
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

PACKAGE = Path(__file__).resolve().parents[1]
STABLE = "1.100.0"
NIGHTLY = "nightly-2026-08-01"
PUBLIC_API = "0.52.0"


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def output(*args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs)


def signed_api(flags, reference):
    rendered = output("cargo", f"+{NIGHTLY}", "public-api", "--color", "never", "-s", *flags, cwd=PACKAGE)
    expected = (PACKAGE / "checks" / reference).read_text()
    if expected != rendered:
        raise ValueError("".join(difflib.unified_diff(expected.splitlines(True), rendered.splitlines(True),
                                                       fromfile=reference, tofile="built API")))


def check_archive():
    """Runs inside the mount/network namespace, where no checkout or existing build is mounted."""
    if Path("/workspaces").exists() or os.environ.get("RUSTFLAGS") or shutil.which("ryo"):
        raise ValueError("isolated environment contains a product or caller configuration")
    lock = tomllib.loads((PACKAGE / "Cargo.lock").read_text())
    locked = {(p["name"], p["version"]) for p in lock["package"] if "source" in p}
    mounted = set()
    for manifest in Path("/locked").glob("*/Cargo.toml"):
        package = tomllib.loads(manifest.read_text())["package"]
        mounted.add((package["name"], package["version"]))
    if locked != mounted or Path("/cargo/registry/src").exists():
        raise ValueError(f"mounted external sources differ from Cargo.lock: {locked ^ mounted}")
    print(f"isolated archive: exactly {len(mounted)} locked external sources", flush=True)
    run("cargo", "fmt", "--all", "--", "--check", cwd=PACKAGE)
    features = tomllib.loads((PACKAGE / "Cargo.toml").read_text())["features"]
    modes = [([], "api.txt"), *((["--features", feature], f"api-{feature}.txt") for feature in features if feature != "default")]
    if len(modes) > 1:
        modes.append((["--all-features"], "api-all.txt" if len(modes) > 2 else modes[1][1]))
    for flags, api in modes:
        base = ["--locked", "--offline", *flags]
        run("cargo", "check", *base, "--all-targets", cwd=PACKAGE)
        run("cargo", "clippy", *base, "--all-targets", "--", "-D", "warnings", cwd=PACKAGE)
        run("cargo", "test", *base, "--all-targets", cwd=PACKAGE)
        run("cargo", "test", *base, "--doc", cwd=PACKAGE)
        run("cargo", "bench", *base, "--bench", "off", "--", "--sample-count", "3", cwd=PACKAGE)
        signed_api(flags, api)
    # Cargo resolves a path to the installed archive from an independently named package.
    client = Path("/tmp/file-scanner")
    (client / "src").mkdir(parents=True)
    (client / "Cargo.toml").write_text('[package]\nname="file-scanner"\nversion="0.1.0"\nedition="2024"\n'
                                       '[dependencies]\ninstrumentation={package="idiomatic-instrumentation",path="/subject"}\n')
    shutil.copyfile(PACKAGE / "examples/file_scanner.rs", client / "src/main.rs")
    inputs = client / "input"
    inputs.mkdir()
    (inputs / "one").write_text("1")
    (inputs / "two").write_text("2")
    (inputs / "subdirectory").mkdir()
    run("cargo", "generate-lockfile", "--offline", cwd=client)
    scanned = output("cargo", "run", "--locked", "--offline", "--quiet", "--", inputs, cwd=client).strip()
    if scanned != "2":
        raise ValueError(f"file scanner reported {scanned!r}, expected two regular files")
    observed = output("cargo", "run", "--locked", "--offline", "--quiet", "--", inputs, "--counts", cwd=client)
    if sorted(observed.splitlines()) != ["2", "files_scanned=2", "files_skipped=1"]:
        raise ValueError(f"external observer reported {observed!r}")
    print("standalone Cargo file-scanner: 2 files, files_scanned=2, files_skipped=1")
    (client / "src/main.rs").write_text("""
use instrumentation::{Instruments as _, MeasurementCount, recording::Recorder};
fn main() {
    let kit = Recorder::default();
    kit.leave(kit.enter("independent.scanner".into()), &[MeasurementCount {
        name: "files_scanned".into(), value: 0.into(),
    }]);
    let report = kit.snapshot().unwrap();
    let count = report.threads[&std::thread::current().id()].points["independent.scanner"].counts["files_scanned"];
    assert_eq!(count, 0);
}
""")
    missing = subprocess.run(["cargo", "check", "--locked", "--offline"], cwd=client, capture_output=True, text=True)
    if missing.returncode == 0 or not re.search(r"unresolved import .*instrumentation::recording", missing.stderr):
        raise ValueError(f"default unexpectedly exposed the recorder or failed for another reason: {missing.stderr}")
    manifest = client / "Cargo.toml"
    manifest.write_text(manifest.read_text().replace('path="/subject"', 'path="/subject",features=["recording"]'))
    run("cargo", "run", "--locked", "--offline", "--quiet", cwd=client)
    print("independent Cargo client: recorder unavailable by default and working when selected")



def archive(output_parent, api_tool):
    package_doc = tomllib.loads((PACKAGE / "Cargo.toml").read_text())["package"]
    run("cargo", "package", "--no-verify", "--locked", "--offline", "--allow-dirty", "--target-dir", output_parent, cwd=PACKAGE)
    name = f"{package_doc['name']}-{package_doc['version']}"
    with tarfile.open(output_parent / "package" / f"{name}.crate") as source:
        source.extractall(output_parent, filter="data")
    # Expose only archives selected by this package's lock. A shared host index can contain product sources.
    vendor = output_parent / "locked-sources"
    vendor_config = output_parent / "config.toml"
    run("cargo", "vendor", "--locked", "--offline", vendor, cwd=PACKAGE, stdout=subprocess.DEVNULL)
    vendor_config.write_text('[source.crates-io]\nreplace-with="locked"\n[source.locked]\ndirectory="/locked"\n')
    rustup_exe = shutil.which("rustup")
    if not rustup_exe:
        raise ValueError("rustup is required to build the archive with its pinned toolchains")
    rustup = Path(rustup_exe).resolve()
    rust_home = Path(output("rustup", "show", "home").strip())
    mounts = ["--ro-bind", "/usr", "/usr", "--tmpfs", "/usr/local", "--symlink", "usr/bin", "/bin",
              "--symlink", "usr/lib", "/lib", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
              "--dir", "/tmp/home", "--dir", "/cargo/bin", "--ro-bind", str(rustup), "/cargo/bin/rustup",
              "--ro-bind", str(rust_home), "/rustup", "--ro-bind", str(api_tool), "/cargo/bin/cargo-public-api",
              "--ro-bind", str(vendor), "/locked", "--ro-bind", str(vendor_config), "/cargo/config.toml"]
    if Path("/etc/alternatives").exists():
        mounts += ["--ro-bind", "/etc/alternatives", "/etc/alternatives"]
    if Path("/lib64").exists():
        mounts += ["--ro-bind", "/lib64", "/lib64"]
    for tool in ["cargo", "rustc", "rustdoc", "cargo-clippy", "clippy-driver", "cargo-fmt", "rustfmt"]:
        mounts += ["--symlink", "rustup", "/cargo/bin/" + tool]
    target = output_parent / "empty-target"
    target.mkdir()
    run("bwrap", "--unshare-net", "--die-with-parent", *mounts, "--ro-bind", str(output_parent / name), "/subject",
        "--bind", str(target), "/out", "--chdir", "/subject", "--clearenv",
        "--setenv", "PATH", "/cargo/bin:/usr/bin", "--setenv", "HOME", "/tmp/home",
        "--setenv", "CARGO_HOME", "/cargo", "--setenv", "RUSTUP_HOME", "/rustup", "--setenv", "RUSTUP_TOOLCHAIN", STABLE,
        "--setenv", "CARGO_TARGET_DIR", "/out", "--setenv", "CARGO_NET_OFFLINE", "true",
        "--setenv", "CARGO_BUILD_JOBS", os.environ.get("CARGO_BUILD_JOBS", "6"),
        "/usr/bin/python3", "/subject/checks/isolated.py", "--inside")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inside", action="store_true")
    parser.add_argument(
        "--allow-nightly-build",
        action="store_true",
        help="build cargo-public-api from source into CARGO_HOME when absent on Linux (nightly-only: upstream v0.52.0 ships no Linux prebuilt archive; never used in PR CI)",
    )
    args = parser.parse_args()
    if args.inside:
        check_archive()
        return
    # Bootstrap both pinned toolchains on the host. No product's installer is required.
    for version, components in ((STABLE, ("clippy", "rustfmt")), (NIGHTLY, ())):
        installed = subprocess.run(["rustup", "component", "list", "--toolchain", version, "--installed"],
                                   capture_output=True, text=True)
        if installed.returncode or any(not any(line.startswith(name + "-") for line in installed.stdout.splitlines())
                                       for name in components):
            install_args = [arg for name in components for arg in ("--component", name)]
            run("rustup", "toolchain", "install", version, "--profile", "minimal", *install_args)
    with tempfile.TemporaryDirectory(prefix="instrumentation-archive-") as temporary:
        work = Path(temporary)
        api_tool = shutil.which("cargo-public-api")
        expected_version = f"cargo-public-api {PUBLIC_API}"
        installed_version = output(api_tool, "--version").strip() if api_tool else ""
        if not api_tool or installed_version != expected_version:
            if not args.allow_nightly_build:
                raise RuntimeError(
                    f"expected {expected_version} on PATH, found {installed_version or 'nothing'!r}; "
                    "pass --allow-nightly-build in nightly CI (cargo-public-api 0.52.0 ships no Linux prebuilt archive)"
                )
            cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
            run("cargo", "install", "--locked", "--version", PUBLIC_API, "--root", str(cargo_home), "cargo-public-api")
            api_tool = str(cargo_home / "bin" / "cargo-public-api")
        # Only the host prepares the pinned registry and builds the analysis tool; the archive gate is entirely offline.
        run("cargo", "fetch", "--locked", cwd=PACKAGE)
        archive(work, api_tool)


if __name__ == "__main__":
    main()
