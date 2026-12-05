"""Compare the scaffold main shipped with the Ryo provider and distribution placements."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import tomllib


MAIN = "f4ae3bd802f030ef4a65e593c979723a1962d564"
PRODUCT = Path(__file__).resolve().parents[1]
REPOSITORY = PRODUCT.parents[1]
FIXTURE = Path(__file__).parent / "fixtures/main-provider-replay"
PROVIDERS = ("css", "go", "html", "json", "markdown", "python", "rust", "toml", "typescript")


def check_published_releases():
    trees = subprocess.check_output(
        ["git", "ls-tree", "-r", "-d", "--name-only", MAIN, "--", "tastemaker", "crates/ryo/tastemaker"],
        cwd=REPOSITORY, text=True)
    releases = [path for path in trees.splitlines() if re.search(r"/(?:rules|specs|templates)/[^/]+/\d+\.\d+\.\d+$", path)]
    if not releases:
        raise ValueError(f"No published Tastemaker releases found at {MAIN}")
    subprocess.run(["git", "diff", "--exit-code", MAIN, "--", *releases], cwd=REPOSITORY, check=True)
    print(f"main: {len(releases)} published release trees match", flush=True)


def archive_main(destination):
    # The historical manifest resolves its original definition tree and transitive dependencies.
    paths = ("tastemaker", "crates/ryo/tastemaker", "crates/tastemaker/cli/tests/fixtures")
    with TemporaryDirectory() as scratch:
        archive = Path(scratch) / "definitions.tar"
        subprocess.run(["git", "archive", "-o", str(archive), MAIN, *paths], cwd=REPOSITORY, check=True)
        with tarfile.open(archive) as reader:
            reader.extractall(destination, filter="data")
    product = destination / "crates/ryo"
    for name in ("tastemaker.toml", "tastemaker.lock"):
        fixture = FIXTURE / ("tastemaker.toml.in" if name.endswith(".toml") else name)
        expected = subprocess.check_output(["git", "show", f"{MAIN}:crates/ryo/{name}"], cwd=REPOSITORY)
        if fixture.read_bytes() != expected:
            raise ValueError(f"{fixture} differs from main at {MAIN}")
        shutil.copyfile(fixture, product / name)
    return product


def current_inputs(destination):
    for name in ("tastemaker", "crates/ryo/tastemaker"):
        shutil.copytree(REPOSITORY / name, destination / name)
    product = destination / "crates/ryo"
    for name in ("tastemaker.toml", "tastemaker.lock"):
        shutil.copyfile(PRODUCT / name, product / name)
    return product


def check_render(tm, workspace, language, historical):
    path = Path("languages", language) if historical else Path("crates/languages", f"idiomatic-sh-ryo-{language}")
    for template in ("language-cargo", "language-lib", "language-conformance-test"):
        subprocess.run([tm, "scaffold", "idiomatic.ryo/language/" + template, "--at", path],
                       cwd=workspace, check=True, stdout=subprocess.DEVNULL)
    provider = workspace / path
    manifest = tomllib.loads((provider / "Cargo.toml").read_text())
    conformance = (provider / "tests/conformance.rs").read_text()
    library = (provider / "src/lib.rs").read_text()
    if manifest["lib"]["name"] != f"ryo_{language}" or f"&ryo_{language}::linked()" not in conformance:
        raise ValueError(f"{path} does not test its own provider")
    if historical:
        if ("ryo::languages::contract::conformance(" not in conformance or
                "fixtures" not in manifest["dev-dependencies"]["ryo"]["features"] or "pub mod fixtures;" not in library):
            raise ValueError(f"{path} does not reproduce main's shared test surface")
    else:
        if any("features" in dep for dep in manifest["dev-dependencies"].values()) or manifest.get("features"):
            raise ValueError(f"{path} activates a feature for its tests")
        if not all(mark in conformance for mark in ("mod support;", "support::conformance(", "&support::expected()")):
            raise ValueError(f"{path} does not compose its local conformance support")
        if any(f"#[cfg(test)]\npub(crate) mod {module};" not in library for module in ("cases", "fixtures")):
            raise ValueError(f"{path} exposes or omits the provider's private test modules")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tm", type=Path, required=True)
    tm = str(parser.parse_args().tm.resolve(strict=True))
    check_published_releases()
    with TemporaryDirectory() as directory:
        base = Path(directory)
        for historical in (True, False):
            root = base / ("main" if historical else "current")
            (root / ".git").mkdir(parents=True)
            workspace = archive_main(root) if historical else current_inputs(root)
            observed = workspace if historical else PRODUCT
            releases = (("language@0.4.19", "idiomatic-project@0.3.6", "cli@0.13.0",
                         "benchmark-outside-runtime@0.1.0", "language-depends-on-ryo-only@0.2.0",
                         "benchmark-collector@0.1.1", "benchmark-linter@0.2.5", "benchmark@0.2.7") if historical else
                        ("language@0.5.4", "idiomatic-project@0.3.7", "cli@0.14.2",
                         "benchmark-outside-runtime@0.1.1", "language-depends-on-ryo-only@0.3.0",
                         "benchmark-collector@0.1.2", "benchmark-linter@0.2.6", "benchmark@0.2.8"))
            subprocess.run([tm, "validate", *releases], cwd=observed, check=True)
            for language in PROVIDERS:
                check_render(tm, workspace, language, historical)
            print(f"{root.name}: {len(PROVIDERS)} provider manifests, library roots and conformance tests match", flush=True)


if __name__ == "__main__":
    main()
