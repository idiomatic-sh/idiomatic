#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Installs every command-line tool the repository's checks run, each at the version declared for it, so the checks name bare tools.

    uv run --script tools/install.py                             install everything (`--profile full`)
    uv run --script tools/install.py --profile pull-request --no-build
    uv run --script tools/install.py --profile root --no-build
    uv run --script tools/install.py --profile pr-lint --no-build
    uv run --script tools/install.py --profile pr-dylint --no-build
    uv run --script tools/install.py --profile pr-rust --no-build
    uv run --script tools/install.py --profile full --no-build
    uv run --script tools/install.py --profile model-check --no-build
    uv run --script tools/install.py --profile fuzz --no-build

Where a version is declared:

- a Rust tool more than one product runs, or that no product declares, once, in `ROOT_CRATES` below; our own tools are installed at
  the version the root's own file names (`tastemaker = "x.y.z"` in `tastemaker.toml`, `asymptote = "x.y.z"` in `asymptote.toml`), the
  line the tool checks itself against on every run; `ryo` at the version written beside it below. Each is pinned apart from its
  product's workspace version, so a change that bumps a product still installs the release before it. Locally (without `--no-build`),
  a tool whose declared version is the version its own crate has in this tree and that crates.io does not hold yet is built from that
  crate (`cargo install --locked --path`). With `--no-build` (enabled in CI), compiling any tool from source is hard-banned.
- a Rust tool only one product runs, in that product's `[workspace.metadata.bin]` (its `projects/*/Cargo.toml`):
  `name = { version = "x.y.z", locked = true, bins = [...] }`. A tool is
  declared in one place: one `ROOT_CRATES` holds, or another product's manifest declares, is an error.
- `cargo-dylint` and `dylint-link`, in `tools/lints/Cargo.toml` (`dylint_linting`): a library loads only into the dylint of its own version.
- the opt-in verification tools, in `VERIFICATION_CRATES` below, installed only by their dedicated profiles.
- the nightly toolchain, in `projects/ryo/Cargo.toml` (`[workspace.metadata.api] nightly`).
- everything that is not Rust, in `TOOLS` below: it has no manifest here; the full profile's npm-installed
  tools in `NODE_TOOLS`.
- the `gh` extensions, in `GH_EXTENSIONS` below: `gh extension install <repository> --pin <tag>`.
- `cargo-binstall`, which installs the prebuilt Rust tools, in `BINSTALL` below: its official release archive for this machine, checked
  against the SHA-256 recorded there, never compiled.

A Rust tool is fetched prebuilt with `cargo binstall`, which may not compile it: no tool is compiled from a registry. Our own published
tools (`idiomatic-sh-*`) are fetched directly from their GitHub Release archive, verified against `SHA256SUMS`, so jobs without a Rust
toolchain (`pull-request`, `root`) install `asymptote` and `tm` without installing Rust or `cargo-binstall`. A tool with no prebuilt
release for a machine is named in its `unavailable` (the machine's target) with the reason, and is not installed there: the groups that
run it do not run on that machine. Any other missing prebuilt fails the install. A tool whose release ships archives cargo-binstall does
not find (a gzipped executable, or a tar.gz or zip holding it), Rust or not, is in `ARCHIVES`, each archive's SHA-256 recorded. A tool
whose installed version is the declared one is left as it is.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import time
import tomllib
import urllib.error
import urllib.request
import zipfile
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
USER_AGENT = "idiomatic-tools-install/1.0"
RETRYABLE_STATUSES = frozenset({429, 500, 502, 503, 504})


def open_url(url: str, *, attempts: int = 3):
    """Opens `url` with an explicit User-Agent header, retrying transient HTTP 429/5xx and transport errors."""
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    for attempt in range(1, attempts + 1):
        try:
            return urllib.request.urlopen(request)  # noqa: S310 - a fixed https URL
        except urllib.error.HTTPError as error:
            if error.code not in RETRYABLE_STATUSES or attempt == attempts:
                raise
            time.sleep(float(attempt))
        except urllib.error.URLError:
            if attempt == attempts:
                raise
            time.sleep(float(attempt))
    raise AssertionError("unreachable")

# cargo-binstall, from its release archive for this machine, each archive's SHA-256 as downloaded from the release.
BINSTALL = {
    "version": "1.23.0",
    "sha256": {
        "x86_64-unknown-linux-musl.tgz": "64bf954c68bb558431deeabecaec7687edd5541c2189ee263bb8bc18bc4fdf55",
        "aarch64-unknown-linux-musl.tgz": "ba9b7bf426c7b7375825cd3fa367c3f8a632ca7c6c546fdcb738114b167f4103",
        "x86_64-apple-darwin.zip": "5b4d6cd99651318e17a26ed9bab7505de0f496d88793a7735a0fc6e2079efe83",
        "aarch64-apple-darwin.zip": "0f679c0bc992c6b84fdcbb0f65492588447d26596ef387cb6cb1ba41ad8ceb33",
        "x86_64-pc-windows-msvc.zip": "f4641479477aca40387e88297e3813fab8e44a8d21f25faa44e0ff33e2bc1726",
        "aarch64-pc-windows-msvc.zip": "a3996cbd0c7fa2be599bd52eaf70ccd8c0dce4cce8d01345d486f47b0e0ee0f9",
    },
}
BINSTALL_URL = "https://github.com/cargo-bins/cargo-binstall/releases/download/v{version}/cargo-binstall-{asset}"


def pinned(tool: str, root: Path = ROOT) -> str:
    """The version of our own `tool` the repository needs: the `<tool> = "x.y.z"` line of the root `<tool>.toml`, which the tool
    itself checks on every run."""
    return tomllib.loads((root / f"{tool}.toml").read_text(encoding="utf-8"))[tool]


@dataclass(frozen=True)
class Crate:
    """A Rust tool: the crate, its version, and the options it is built with."""

    name: str
    version: str
    bins: tuple[str, ...] = ()
    default_features: bool = True
    features: tuple[str, ...] = ()
    # The machines (targets) it has no prebuilt release for, each with the reason: it is not installed there.
    unavailable: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class Profile:
    """A named subset of tools to install for a CI job or developer workflow."""

    crates: frozenset[str] | None  # None means all crates (ROOT_CRATES + declared_crates + dylint)
    archives: frozenset[str] | None  # None means all ARCHIVES
    python_tools: frozenset[str] | None  # None means all TOOLS
    node_tools: bool = False
    gh_extensions: bool = False
    nightly: bool = False


# Rust tools shared by multiple products or installed by repository jobs.
ROOT_CRATES = [
    Crate("idiomatic-sh-tastemaker", pinned("tastemaker"), bins=("tm",)),
    Crate("idiomatic-sh-asymptote", pinned("asymptote"), bins=("asymptote",)),
    Crate("idiomatic-sh-ryo", "0.2.4", bins=("ryo",)),
    Crate("cargo-deny", "0.20.2"),
    Crate("cargo-nextest", "0.9.146"),
    Crate("cargo-hack", "0.6.45"),
    Crate("cargo-mutants", "27.1.0"),
    # Its release ships Linux x64 and macOS arm64 alone, the machines the `clippy` and `clippy-all` groups run on.
    Crate(
        "clippy-sarif",
        "0.8.0",
        unavailable={
            "aarch64-unknown-linux-gnu": "no aarch64 Linux archive in its release",
            "x86_64-pc-windows-msvc": "no Windows archive in its release",
        },
    ),
    Crate("cargo-llvm-cov", "0.9.1"),
    # `msrv` runs on Linux x64.
    Crate("cargo-msrv", "0.19.6", unavailable={"aarch64-unknown-linux-gnu": "no aarch64 Linux archive in its release"}),
    Crate("hyperfine", "1.20.0"),
    # Reclaims stale build directories; it works across workspaces.
    Crate("cargo-sweep", "0.8.0"),
]

# Keep these out of general installs, including unrelated nightly rows.
VERIFICATION_CRATES = [
    Crate("kani-verifier", "0.68.0", bins=("kani", "cargo-kani")),
    Crate("cargo-fuzz", "0.13.2"),
]

# The tools that are not Rust: the command each installs, its package and version, and what it needs beside it.
TOOLS = {
    "yamllint": {"package": "yamllint", "version": "1.37.1"},
    "ec": {"package": "editorconfig-checker", "version": "3.11.1"},
    "typos": {"package": "typos", "version": "1.49.0"},
    "actionlint": {"package": "actionlint-py", "version": "1.7.12.24"},
    "zizmor": {"package": "zizmor", "version": "1.33.1"},
    "shellcheck": {"package": "shellcheck-py", "version": "0.11.0.1"},
    "cz": {"package": "commitizen", "version": "4.17.0"},
    "pytest": {"package": "pytest", "version": "9.1.1", "python": "3.12", "with": ["pyyaml==6.0.3"]},
    "ruff": {"package": "ruff", "version": "0.16.5"},
    # The release job builds wheels with maturin.
    "maturin": {"package": "maturin", "version": "1.15.0"},
}

# Additional package managers installed by npm in the full profile: command -> version.
NODE_TOOLS = {"pnpm": "11.25.0", "bun": "1.4.4"}
# The gh extensions, by repository, each at the release tag it is pinned to: gh-stack opens the stacked pull requests.
GH_EXTENSIONS = {"github/gh-stack": "v0.2.1"}


def check_profile(*tools: str, nightly: bool = False, compiles: bool = True) -> Profile:
    """Install Asymptote and the Cargo tools used by one check."""
    return Profile(
        crates=frozenset({"idiomatic-sh-asymptote", *tools}),
        archives=frozenset({"sccache"}) if compiles else frozenset(),
        python_tools=frozenset(),
        nightly=nightly,
    )


# Named install profiles: each CI job installs ONLY the prebuilt tools its checks run.
PROFILES: dict[str, Profile] = {
    "pull-request": Profile(
        crates=frozenset({"idiomatic-sh-asymptote"}),
        archives=frozenset(),
        python_tools=frozenset({"cz"}),
        node_tools=False,
        gh_extensions=False,
        nightly=False,
    ),
    "root": Profile(
        crates=frozenset({"idiomatic-sh-asymptote", "idiomatic-sh-tastemaker"}),
        archives=frozenset({"taplo", "betterleaks"}),
        python_tools=frozenset({"yamllint", "ec", "typos", "actionlint", "zizmor", "shellcheck", "pytest", "cz"}),
        node_tools=False,
        gh_extensions=False,
        nightly=False,
    ),
    "pr-lint": check_profile("idiomatic-sh-tastemaker", "cargo-deny"),
    "pr-dylint": check_profile("cargo-dylint", "dylint-link"),
    "pr-crate": check_profile("cargo-nextest"),
    "pr-cross": check_profile("cargo-nextest"),
    "pr-cross-api": check_profile("cargo-nextest", "cargo-public-api", "cargo-semver-checks", nightly=True),
    "pr-tests": check_profile("hyperfine"),
    "pr-coverage": check_profile("cargo-llvm-cov", "cargo-nextest"),
    "pr-gates": check_profile("clippy-sarif", "cargo-hack"),
    "pr-msrv": check_profile("cargo-msrv"),
    "pr-perf": check_profile(),
    "pr-rust": check_profile("idiomatic-sh-tastemaker", "cargo-nextest", "cargo-deny", "clippy-sarif"),
    "model-check": check_profile("kani-verifier"),
    "fuzz": check_profile("cargo-fuzz", nightly=True),
    "cpu-instructions": check_profile(),
    "full": Profile(
        crates=None,
        archives=None,
        python_tools=None,
        node_tools=True,
        gh_extensions=True,
        nightly=True,
    ),
}


def declared_crates(root: Path = ROOT, shared: list[Crate] = ROOT_CRATES + VERIFICATION_CRATES) -> list[Crate]:
    """Every tool a product declares in `[workspace.metadata.bin]`; one `shared` holds or another product declares is an error."""
    found: dict[str, Crate] = {}
    declared_once = {crate.name for crate in shared}
    for manifest in sorted(root.glob("projects/*/Cargo.toml")):
        bins = tomllib.loads(manifest.read_text(encoding="utf-8")).get("workspace", {}).get("metadata", {}).get("bin", {})
        for name, entry in bins.items():
            entry = {"version": entry} if isinstance(entry, str) else entry
            crate = Crate(
                name=name,
                version=entry["version"],
                bins=tuple(entry.get("bins", ())),
                default_features=entry.get("default-features", True),
                features=tuple(entry.get("features", ())),
                unavailable=dict(entry.get("unavailable", {})),
            )
            if name in declared_once:
                sys.exit(f"{manifest}: {name} is declared once for the repository, in tools/install.py")
            if name in found:
                sys.exit(f"{manifest}: {name} is declared by another product too: declare it once, in tools/install.py")
            found[name] = crate
    return list(found.values())


def dylint_version(root: Path = ROOT) -> str:
    """The version of `dylint_linting` the lints are built against."""
    manifest = tomllib.loads((root / "tools/lints/Cargo.toml").read_text(encoding="utf-8"))
    return manifest["dependencies"]["dylint_linting"].removeprefix("=")


def nightly(root: Path = ROOT) -> str:
    """The pinned toolchain for SDK rustdoc JSON, cargo-public-api and fuzzing."""
    return tomllib.loads((root / "projects/ryo/Cargo.toml").read_text(encoding="utf-8"))["workspace"]["metadata"]["api"]["nightly"]


def run(argv: list[str], check: bool = True, capture: bool = False) -> subprocess.CompletedProcess[str]:
    print("+", " ".join(argv), flush=True)
    return subprocess.run(argv, check=check, text=True, encoding="utf-8", capture_output=capture, stdin=subprocess.DEVNULL)


def installed_node(command: str) -> str:
    """The version `command --version` answers; empty where there is none."""
    found = shutil.which(command)
    if found is None:
        return ""
    answered = run([found, "--version"], check=False, capture=True)
    return answered.stdout.strip() if answered.returncode == 0 else ""


def installed_gh_extensions() -> dict[str, str]:
    """The extensions `gh extension list` names: repository -> pinned tag."""
    listing = run(["gh", "extension", "list"], capture=True).stdout
    return {fields[1]: fields[2] for line in listing.splitlines() if len(fields := line.split("\t")) >= 3}


def install_gh_extensions(installed: dict[str, str]) -> list[str]:
    """Installs each of `GH_EXTENSIONS` not installed at its pinned tag, replacing one at another tag; returns the ones it installed."""
    done = []
    for repository, tag in GH_EXTENSIONS.items():
        if installed.get(repository) == tag:
            continue
        replace = ["--force"] if repository in installed else []
        run(["gh", "extension", "install", repository, "--pin", tag, *replace])
        done.append(f"{repository}@{tag}")
    return done


def installed_crates() -> dict[str, tuple[str, str]]:
    """The crates `cargo install` and `cargo binstall` left: crate -> (version, source)."""
    if shutil.which("cargo") is None:
        return {}
    listing = run(["cargo", "install", "--list"], capture=True).stdout
    found = {}
    for line in listing.splitlines():
        matched = re.fullmatch(r"(\S+) v(\S+?)(?: \((.*)\))?:", line)
        if matched:
            found[matched[1]] = (matched[2], matched[3] or "")
    return found


def installed_python() -> dict[str, tuple[str, frozenset[str], str]]:
    """The packages `uv tool install` left: package -> (version, the requirements installed with it, its Python's minor version)."""
    listing = run(["uv", "tool", "list", "--show-with", "--show-python"], capture=True).stdout
    found = {}
    for line in listing.splitlines():
        matched = re.fullmatch(r"(\S+) v(\S+)(?: \[with: ([^]]*)\])? \[\w+ (\d+\.\d+)\S*\]", line)
        if matched:
            found[matched[1]] = (matched[2], frozenset(filter(None, (matched[3] or "").split(", "))), matched[4])
    return found


def stale_tool(tool: dict, installed: dict[str, tuple[str, frozenset[str], str]]) -> str | None:
    """Why the installed Python tool is not the declared one (its version, what is installed with it, or its Python); None where it is."""
    have = installed.get(tool["package"])
    if have is None:
        return "not installed"
    version, extras, python = have
    if version != tool["version"]:
        return f"installed {version}, declared {tool['version']}"
    if extras != frozenset(tool.get("with", [])):
        return f"installed with {', '.join(sorted(extras)) or 'nothing'}, declared with {', '.join(tool.get('with', [])) or 'nothing'}"
    if "python" in tool and python != tool["python"]:
        return f"installed on Python {python}, declared {tool['python']}"
    return None


def meets(installed: str, declared: str) -> bool:
    """Whether the `installed` version is the one `declared` asks for: a full `x.y.z` is that version exactly; `^0.1` or `0.1` is Cargo's
    caret requirement, met by any 0.1.x, compared as numbers."""
    if re.fullmatch(r"\d+\.\d+\.\d+", declared):
        return installed == declared
    wanted = re.fullmatch(r"\^?(\d+(?:\.\d+){0,2})", declared)
    have = re.match(r"(\d+)\.(\d+)\.(\d+)", installed)
    if wanted is None or have is None:
        return installed == declared
    parts = [int(part) for part in wanted.group(1).split(".")]
    floor = parts + [0] * (3 - len(parts))
    pivot = next((place for place, part in enumerate(parts) if part), len(parts) - 1)
    ceiling = [*floor[:pivot], floor[pivot] + 1, *[0] * (2 - pivot)]
    return floor <= [int(part) for part in have.groups()] < ceiling


def stale_crate(crate: Crate, installed: dict[str, tuple[str, str]]) -> str | None:
    """Why the installed crate is not the declared one; None where it is."""
    have = installed.get(crate.name)
    if have is None:
        return "not installed"
    if not meets(have[0], crate.version):
        return f"installed {have[0]}, declared {crate.version}"
    return None


def own_bin_installed(crate: Crate, bin_dir: Path) -> bool:
    """Whether every binary of our own `crate` is already present in `bin_dir` at `crate.version`."""
    commands = crate.bins or (crate.name,)
    for command in commands:
        name = command + (".exe" if os.name == "nt" else "")
        found = shutil.which(name, path=str(bin_dir))
        if not found:
            return False
        answered = run([found, "--version"], check=False, capture=True)
        if answered.returncode != 0:
            return False
        tokens = answered.stdout.strip().split()
        if len(tokens) < 2 or not meets(tokens[1].lstrip("v"), crate.version):
            return False
    return True


def install_own_release(crate: Crate, host: str, bin_dir: Path) -> str:
    """Installs our own `crate` directly from its verified GitHub Release archive into `bin_dir` (needs no Rust/cargo)."""
    if host in crate.unavailable:
        return f"not installed: {crate.unavailable[host]}"
    if own_bin_installed(crate, bin_dir):
        return "installed"
    archive = f"{crate.name}-{host}" + (".zip" if host.endswith("-windows-msvc") else ".tar.gz")
    try:
        with open_url(RELEASE_URL.format(name=crate.name, version=crate.version, file="SHA256SUMS")) as response:
            sums = {file: digest for digest, file in (line.split() for line in response.read().decode().splitlines() if line.strip())}
    except urllib.error.HTTPError as error:
        sys.exit(f"{crate.name} {crate.version} has no verified GitHub Release archive for {host}: HTTP {error.code}")
    if archive not in sums:
        sys.exit(f"{crate.name} {crate.version}: its SHA256SUMS names no {archive}")
    data = fetched(RELEASE_URL.format(name=crate.name, version=crate.version, file=archive), sums[archive])
    bin_dir.mkdir(parents=True, exist_ok=True)
    for command in crate.bins or (crate.name,):
        name = command + (".exe" if os.name == "nt" else "")
        content = unpacked(data, archive, name)
        (bin_dir / name).write_bytes(content)
        (bin_dir / name).chmod(0o755)
    return "prebuilt release"


def install_crate(crate: Crate, host: str) -> str:
    """Installs `crate` on `host` and says how: prebuilt, or not at all where it names `host` unavailable."""
    options = ([] if crate.default_features else ["--no-default-features"]) + (["--features", ",".join(crate.features)] if crate.features else [])
    if host in crate.unavailable:
        return f"not installed: {crate.unavailable[host]}"
    if options:
        sys.exit(f"{crate.name}: a prebuilt release has no features to choose")
    ours = crate.name.startswith(OURS)
    # Ours fetches the archive of this very target, the one `verify_release` checks.
    # Kani's proxy downloads a verifier bundle for its own build target. There is no musl bundle.
    # cargo-fuzz uses its own build target for sanitizer builds, which fail with musl.
    targets = ["--targets", host] if ours or crate.name in {"kani-verifier", "cargo-fuzz"} else []
    argv = ["cargo", "binstall", "--no-confirm", "--locked", "--force", "--disable-strategies", "compile", *targets, f"{crate.name}@{crate.version}"]
    if run(argv, check=False).returncode != 0:
        sys.exit(f"{crate.name} {crate.version} has no prebuilt release for {host}: name {host} in its `unavailable` with the reason")
    if ours:
        verify_release(crate, host, Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "bin")
    return "prebuilt"


# crates.io's sparse index, which names every published version of a crate, one JSON line each.
INDEX_URL = "https://index.crates.io/{path}"


def published(name: str) -> set[str]:
    """The versions of `name` crates.io holds; none where it holds no such crate."""
    lowered = name.lower()
    path = {1: "1/{0}", 2: "2/{0}", 3: "3/{1}/{0}"}.get(len(lowered), "{2}/{3}/{0}").format(lowered, lowered[:1], lowered[:2], lowered[2:4])
    try:
        with open_url(INDEX_URL.format(path=path)) as response:
            lines = response.read().decode().splitlines()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return set()
        raise
    return {json.loads(line)["vers"] for line in lines if line.strip()}


def tree_crates(root: Path = ROOT) -> dict[str, tuple[Path, str]]:
    """Every package of a product's workspace in this tree (`projects/*/Cargo.toml`'s members): name -> (its directory, its version)."""
    found = {}
    for workspace in sorted(root.glob("projects/*/Cargo.toml")):
        manifest = tomllib.loads(workspace.read_text(encoding="utf-8"))["workspace"]
        version = manifest.get("package", {}).get("version")
        for member in manifest.get("members", []):
            for directory in sorted(workspace.parent.glob(member)):
                if not (directory / "Cargo.toml").is_file():
                    continue
                package = tomllib.loads((directory / "Cargo.toml").read_text(encoding="utf-8")).get("package", {})
                if "name" in package:
                    own = package.get("version", version)
                    found[package["name"]] = (directory, version if isinstance(own, dict) else own)
    return found


def unreleased(crate: Crate, tree: dict[str, tuple[Path, str]], released=published) -> Path | None:
    """The directory of `crate` in this tree where the version declared for it is the one its crate there has and crates.io does not
    hold it yet: a product this repository pins at its own unreleased version, built from its sources. None for every other tool."""
    found = tree.get(crate.name)
    if found is None or found[1] != crate.version or crate.version in released(crate.name):
        return None
    return found[0]


def install_from_tree(crate: Crate, directory: Path) -> str:
    """Builds and installs `crate` from its sources at `directory`, its workspace's lock held."""
    run(["cargo", "install", "--locked", "--force", "--path", str(directory)])
    return f"built from {directory}"


# Our own packages, and the GitHub Release each version is published to: `<package>-v<version>`, one archive per target named in
# its `SHA256SUMS`.
OURS = "idiomatic-sh-"
RELEASE_URL = "https://github.com/idiomatic-sh/idiomatic/releases/download/{name}-v{version}/{file}"


def verify_release(crate: Crate, host: str, bin_dir: Path) -> None:
    """Stops the install unless each command cargo-binstall wrote for `crate` is the one in the release archive for `host` whose
    SHA-256 the release's `SHA256SUMS` names."""
    archive = f"{crate.name}-{host}" + (".zip" if host.endswith("-windows-msvc") else ".tar.gz")
    with open_url(RELEASE_URL.format(name=crate.name, version=crate.version, file="SHA256SUMS")) as response:
        sums = {file: digest for digest, file in (line.split() for line in response.read().decode().splitlines() if line.strip())}
    if archive not in sums:
        sys.exit(f"{crate.name} {crate.version}: its SHA256SUMS names no {archive}")
    data = fetched(RELEASE_URL.format(name=crate.name, version=crate.version, file=archive), sums[archive])
    for command in crate.bins:
        name = command + (".exe" if os.name == "nt" else "")
        if archive.endswith(".zip"):
            expected = zipfile.ZipFile(io.BytesIO(data)).read(name)
        else:
            member = tarfile.open(fileobj=io.BytesIO(data), mode="r:gz").extractfile(name)
            if member is None:
                sys.exit(f"{archive} holds no {name}")
            expected = member.read()
        if (bin_dir / name).read_bytes() != expected:
            sys.exit(f"{bin_dir / name} is not the {name} of {archive}, whose SHA-256 SHA256SUMS names")


# Direct release downloads, pinned by version and the SHA-256 of each machine's archive.
ARCHIVES = {
    # Linux hosts use the static musl binary. The directory inside each archive names the release target.
    "sccache": {
        "version": "0.22.0",
        "url": "https://github.com/mozilla/sccache/releases/download/v{version}/sccache-v{version}-{asset}",
        "member": "sccache-v{version}-{stem}/sccache",
        "assets": {
            "x86_64-unknown-linux-gnu": ("x86_64-unknown-linux-musl.tar.gz", "4b3f16ecc0fb2062961848ec79443fe1a925be80b9d1f9a6985a4fbd839e357c"),
            "aarch64-unknown-linux-gnu": ("aarch64-unknown-linux-musl.tar.gz", "cacd62d3ca19167f6ab9a0aeb571bef7b1da368ef008817f3f40074ffa5aceb0"),
            "x86_64-apple-darwin": ("x86_64-apple-darwin.tar.gz", "7120b3b0e8e61736a561d72049f2590baa6c19fddabea7b6f99325a008e48a98"),
            "aarch64-apple-darwin": ("aarch64-apple-darwin.tar.gz", "6dc66b4708994e0fae454f290ec010cb54eb3e1d409580c1c4bd5e99aad0d2ab"),
            "x86_64-pc-windows-msvc": ("x86_64-pc-windows-msvc.zip", "4a66f4175d9492f1b8912113713a4656521f90b9b3cd0189e2ce0f5ccd16ce7d"),
            "aarch64-pc-windows-msvc": ("aarch64-pc-windows-msvc.zip", "04b9c9eb406089d13deebc0135dcb9f29acba52c201b78f8a4d11c93486d1e9d"),
        },
    },
    "taplo": {
        "version": "0.10.0",
        "url": "https://github.com/tamasfe/taplo/releases/download/{version}/taplo-{asset}.gz",
        "assets": {
            "x86_64-unknown-linux-gnu": ("linux-x86_64", "8fe196b894ccf9072f98d4e1013a180306e17d244830b03986ee5e8eabeb6156"),
            "aarch64-unknown-linux-gnu": ("linux-aarch64", "033681d01eec8376c3fd38fa3703c79316f5e14bb013d859943b60a07bccdcc3"),
            "aarch64-apple-darwin": ("darwin-aarch64", "713734314c3e71894b9e77513c5349835eefbd52908445a0d73b0c7dc469347d"),
            "x86_64-apple-darwin": ("darwin-x86_64", "898122cde3a0b1cd1cbc2d52d3624f23338218c91b5ddb71518236a4c2c10ef2"),
            "x86_64-pc-windows-msvc": ("windows-x86_64", "550fdc955343f8a196447a05346ecf8827e391726e4ded577bb00a0a36cf220c"),
            "aarch64-pc-windows-msvc": ("windows-aarch64", "c16a9a1248bdd746fde657b0196bfc47c8bede1e50ae73b7d9d33088a6682180"),
        },
    },
    # Betterleaks release archives contain a single scanner executable alongside the license and README.
    "betterleaks": {
        "version": "2.0.3",
        "url": "https://github.com/betterleaks/betterleaks/releases/download/v{version}/betterleaks_{version}_{asset}",
        "assets": {
            "x86_64-unknown-linux-gnu": ("linux_x64.tar.gz", "08300905d9c526a19712779ba05084a734ed9fdcc633da72a8ec4a708a6ba2ac"),
            "aarch64-unknown-linux-gnu": ("linux_arm64.tar.gz", "8790663ed57553f56aa8b750773c745fc900a5bf88055a224317fea37f096927"),
            "aarch64-apple-darwin": ("darwin_arm64.tar.gz", "66b4ee570aeb0a8183503c89f39c5f619a526756ddc07ceaf67e7903754b7fce"),
            "x86_64-apple-darwin": ("darwin_x64.tar.gz", "3a6dd8b2ccef0d6afedb5cffa32b5fcdafd19dda249f4df6a7366ab3f3c364a4"),
            "x86_64-pc-windows-msvc": ("windows_x64.zip", "16a54819cfa171e42f71ff2814ae88c4bd6d29761b53d2c62b0d0b50f059b2f6"),
            "aarch64-pc-windows-msvc": ("windows_arm64.zip", "c53585ba82ebcf6e04a02e9e0fa79b9742038c8d64d0449659c2ab3559aa95be"),
        },
    },
    # The TypeScript benchmark's reference linter (projects/ryo/languages/typescript/benchmarks/linters/oxlint). Its release ships the
    # standalone executable in a tar.gz (a zip on Windows) as `oxlint-<target>`, the `member`; each SHA-256 is the one GitHub records for
    # the asset. The npm package of the same version is a Node script, so it is not the one installed.
    "oxlint": {
        "version": "1.76.0",
        "url": "https://github.com/oxc-project/oxc/releases/download/apps_v{version}/oxlint-{asset}",
        "member": "oxlint-{target}",
        "assets": {
            "x86_64-unknown-linux-gnu": ("x86_64-unknown-linux-gnu.tar.gz", "5a01b07e26311b749266794b02dc3f757498fb799e66b117d10c49ec842b59f0"),
            "aarch64-unknown-linux-gnu": ("aarch64-unknown-linux-gnu.tar.gz", "657f88fc484f0ba61bce1cb0c6ce247686d8e3e8e0b62cbc5020131b3852230e"),
            "aarch64-apple-darwin": ("aarch64-apple-darwin.tar.gz", "71071f11d95e3ffc3185f46f29ebc69e099fb141016c2109e1f3580553646d61"),
            "x86_64-apple-darwin": ("x86_64-apple-darwin.tar.gz", "8ce24ce5ab9d2ba8177f33d69a21931cc42b6fcae3658abce9b89cbe3f35c449"),
            "x86_64-pc-windows-msvc": ("x86_64-pc-windows-msvc.zip", "d5d694934a8410f5afca813dfdab5ead910ecb0ed0fac53c01f228c59e7dfed3"),
            "aarch64-pc-windows-msvc": ("aarch64-pc-windows-msvc.zip", "142ffc86915bb5248240ae89a2ef9b1b48c98a927af7667cc047378bef5626fb"),
        },
    },
}


def fetched(url: str, sha256: str) -> bytes:
    """The file at `url`, once its SHA-256 is `sha256`; the install stops on any other."""
    print("+ fetch", url, flush=True)
    with open_url(url) as response:
        data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != sha256:
        sys.exit(f"{url}: SHA-256 {digest}, not the recorded {sha256}")
    return data


def unpacked(data: bytes, asset: str, name: str) -> bytes:
    """The executable `name` from a release archive: the member of that name of a `.tar.gz` or a `.zip`, or the whole of a plain
    `.gz`."""
    if asset.endswith(".tar.gz"):
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            member = archive.extractfile(name)
            if member is None:
                sys.exit(f"{asset}: {name} is not a file")
            return member.read()
    if asset.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            return archive.read(name)
    return gzip.decompress(data)


def install_archive(command: str, host: str, bin_dir: Path) -> str:
    """Puts `command`'s release executable for `host` in `bin_dir` unless the one there answers its version: the archive's `member`
    (`{target}` is the host and `{stem}` the asset without its archive extension), or the command itself."""
    tool = ARCHIVES[command]
    suffix = ".exe" if host.endswith("-windows-msvc") else ""
    name = command + suffix
    found = shutil.which(name, path=str(bin_dir))
    if found:
        answered = run([found, "--version"], check=False, capture=True)
        if answered.returncode == 0 and tool["version"] in answered.stdout.split():
            return "installed"
    if host not in tool["assets"]:
        sys.exit(f"{command} {tool['version']} has no archive recorded for {host}")
    asset, sha256 = tool["assets"][host]
    stem = asset.removesuffix(".tar.gz").removesuffix(".zip")
    member = tool.get("member", command).format(target=host, version=tool["version"], stem=stem) + suffix
    data = unpacked(fetched(tool["url"].format(version=tool["version"], asset=asset), sha256), asset, member)
    bin_dir.mkdir(parents=True, exist_ok=True)
    (bin_dir / name).write_bytes(data)
    (bin_dir / name).chmod(0o755)
    return "prebuilt archive"


def host_target() -> str:
    """This machine's target triple: read from `rustc -vV` when available, or derived from Python's platform on Rust-free jobs."""
    if shutil.which("rustc") is not None:
        said = run(["rustc", "-vV"], capture=True).stdout
        return next(line.removeprefix("host: ") for line in said.splitlines() if line.startswith("host: "))
    arch_map = {"x86_64": "x86_64", "amd64": "x86_64", "aarch64": "aarch64", "arm64": "aarch64"}
    arch = arch_map.get(platform.machine().lower())
    system = platform.system().lower()
    if arch is None:
        sys.exit(f"unsupported architecture: {platform.machine()}")
    if system == "linux":
        return f"{arch}-unknown-linux-gnu"
    if system == "darwin":
        return f"{arch}-apple-darwin"
    if system == "windows":
        return f"{arch}-pc-windows-msvc"
    sys.exit(f"unsupported operating system: {platform.system()}")


def binstall_asset(host: str) -> str:
    """The cargo-binstall archive for `host`: Linux's static musl build on either libc, the platform's own elsewhere."""
    arch = host.split("-", 1)[0]
    if "-linux-" in host:
        return f"{arch}-unknown-linux-musl.tgz"
    if host.endswith("-apple-darwin"):
        return f"{arch}-apple-darwin.zip"
    if host.endswith("-pc-windows-msvc"):
        return f"{arch}-pc-windows-msvc.zip"
    sys.exit(f"no cargo-binstall archive is recorded for {host}")


def binstall_installed() -> str:
    """The version `cargo binstall -V` answers; empty where there is none."""
    found = run(["cargo", "binstall", "-V"], check=False, capture=True)
    return found.stdout.strip() if found.returncode == 0 else ""


def install_binstall(host: str, bin_dir: Path) -> None:
    """Puts cargo-binstall's release archive for `host` in `bin_dir`, once its SHA-256 is the one recorded in `BINSTALL`."""
    asset = binstall_asset(host)
    url = BINSTALL_URL.format(version=BINSTALL["version"], asset=asset)
    archive = fetched(url, BINSTALL["sha256"][asset])
    name = "cargo-binstall.exe" if os.name == "nt" else "cargo-binstall"
    if asset.endswith(".zip"):
        data = zipfile.ZipFile(io.BytesIO(archive)).read(name)
    else:
        member = tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz").extractfile(name)
        if member is None:
            sys.exit(f"{url} holds no {name}")
        data = member.read()
    bin_dir.mkdir(parents=True, exist_ok=True)
    (bin_dir / name).write_bytes(data)
    (bin_dir / name).chmod(0o755)


def parse(argv: list[str]) -> argparse.Namespace:
    """The command line's arguments."""
    parser = argparse.ArgumentParser(prog="tools/install.py", description=__doc__.splitlines()[0])
    parser.add_argument(
        "--profile",
        choices=sorted(PROFILES),
        default="full",
        help="which subset of tools to install (default: full)",
    )
    parser.add_argument(
        "--no-build",
        action="store_true",
        help="hard-ban compiling any tool from source (enabled in CI): fail fast if any pinned tool lacks a verified prebuilt archive",
    )
    return parser.parse_args(argv)


def dylint_crates(root: Path = ROOT) -> list[Crate]:
    """The dylint crates pinned to the `dylint_linting` version of `tools/lints/Cargo.toml`."""
    dylint = dylint_version(root)
    # `dylint` runs on Linux x64.
    windows = {"x86_64-pc-windows-msvc": "no Windows archive in its release"}
    return [Crate("cargo-dylint", dylint, unavailable=windows), Crate("dylint-link", dylint, unavailable=windows)]


def selected_crates(profile: Profile, root: Path = ROOT) -> list[Crate]:
    """The Rust crates `profile` installs."""
    all_list = [*ROOT_CRATES, *declared_crates(root), *dylint_crates(root)]
    if profile.crates is None:
        return all_list
    all_crates = {crate.name: crate for crate in [*all_list, *VERIFICATION_CRATES]}
    return [all_crates[name] for name in sorted(profile.crates)]


def setup_kani(version: str) -> None:
    """The cached bundle links to a Rust toolchain outside KANI_HOME."""
    if home := os.environ.get("MODEL_CHECK_HOME"):
        os.environ["KANI_HOME"] = os.path.expanduser(home)
    bundle = Path(os.environ.get("KANI_HOME", Path.home() / ".kani")) / f"kani-{version}"
    pin = bundle / "rust-toolchain-version"
    if not pin.is_file() or not (bundle / "toolchain").is_symlink():
        run(["cargo", "kani", "setup"])
    elif not (bundle / "toolchain").exists():
        run(["rustup", "toolchain", "install", pin.read_text(encoding="utf-8").strip()])


def main(argv: list[str]) -> int:
    args = parse(argv)
    profile = PROFILES[args.profile]
    if args.profile == "pr-cross" and os.environ.get("API") == "true":
        profile = PROFILES["pr-cross-api"]
    crates = selected_crates(profile)
    own_crates = [crate for crate in crates if crate.name.startswith(OURS)]
    third_party_crates = [crate for crate in crates if not crate.name.startswith(OURS)]
    archives = sorted(ARCHIVES) if profile.archives is None else sorted(profile.archives)
    python_tools = TOOLS if profile.python_tools is None else {k: TOOLS[k] for k in sorted(profile.python_tools)}

    host = host_target()
    bin_dir = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "bin"
    # Ensure bin_dir is on PATH for both this process (e.g. freshly installed cargo-binstall) and subsequent GitHub Actions steps.
    os.environ["PATH"] = f"{bin_dir}{os.pathsep}{os.environ.get('PATH', '')}"
    github_path = os.environ.get("GITHUB_PATH")
    if github_path:
        with Path(github_path).open("a", encoding="utf-8") as handle:
            handle.write(f"{bin_dir}\n")

    how: dict[str, str] = {}
    # Cargo can probe rustc even during setup. Bootstrap the wrapper before any Cargo command.
    for command in archives:
        how[command] = install_archive(command, host, bin_dir)

    tree = tree_crates() if not args.no_build else {}
    built = {crate.name: directory for crate in own_crates if not args.no_build and (directory := unreleased(crate, tree))}
    if "sccache" not in archives and (built or third_party_crates):
        # A minimal profile may still install an unpublished local tool or invoke cargo-binstall.
        os.environ.setdefault("RUSTC_WRAPPER", "")
    for crate in own_crates:
        if crate.name in built:
            how[crate.name] = install_from_tree(crate, built[crate.name])
        else:
            how[crate.name] = install_own_release(crate, host, bin_dir)

    if third_party_crates:
        if binstall_installed() != BINSTALL["version"]:
            install_binstall(host, bin_dir)
        installed = installed_crates()
        for crate in third_party_crates:
            if stale_crate(crate, installed):
                how[crate.name] = install_crate(crate, host)
            if crate.name == "kani-verifier":
                setup_kani(crate.version)

    for name, done in how.items():
        print(f"{name}: {done}", flush=True)

    if python_tools:
        have = installed_python()
        for command, tool in python_tools.items():
            if stale_tool(tool, have):
                extra = [part for each in tool.get("with", []) for part in ("--with", each)]
                python = ["--python", tool["python"]] if "python" in tool else []
                run(["uv", "tool", "install", "--force", *python, *extra, f"{tool['package']}=={tool['version']}"])

    if profile.node_tools:
        stale = [f"{command}@{version}" for command, version in NODE_TOOLS.items() if installed_node(command) != version]
        if stale:
            npm = shutil.which("npm")
            if npm is None:
                sys.exit(f"npm installs {', '.join(stale)}: install Node.js first")
            run([npm, "install", "--global", *stale])

    if profile.gh_extensions:
        if shutil.which("gh") is None:
            sys.exit(f"gh installs {', '.join(GH_EXTENSIONS)}: install the GitHub CLI first")
        install_gh_extensions(installed_gh_extensions())

    if args.profile == "cpu-instructions" and not shutil.which("valgrind"):
        run(["sudo", "apt-get", "update"])
        run(["sudo", "apt-get", "install", "-y", "--no-install-recommends", "valgrind"])

    if profile.nightly:
        toolchains = run(["rustup", "toolchain", "list"], capture=True).stdout
        wanted = nightly()
        if not toolchains.count(wanted):
            run(["rustup", "toolchain", "install", wanted, "--profile", "minimal"])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
