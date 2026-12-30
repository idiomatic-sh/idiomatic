"""What `tools/install.py` promises: each tool is declared once, and every command a check runs bare is one it installs."""

from __future__ import annotations

import importlib.util
import os
import shlex
import subprocess
import sys
from pathlib import Path

import pytest
import tomllib
import yaml

from ci.cli.changed_scope import composition
from ci.core.changed_scope.domain.changes.service import PERF_PRODUCTS
from ci.core.changed_scope.domain.changes.types import Request
from ci.kernel.products.domain.types import PRODUCTS
from ci.kernel.suites.adapters.asymptote.adapter import selector
from ci.kernel.suites.types import Suite

ROOT = Path(__file__).resolve().parents[5]
SPEC = importlib.util.spec_from_file_location("install", ROOT / "tools/install.py")
install = importlib.util.module_from_spec(SPEC)
# A dataclass looks its module up by name while it is defined.
sys.modules["install"] = install
SPEC.loader.exec_module(install)

# Commands the machine provides before any tool is installed.
# setup-python supplies python3, which the checked-in tool config runs (this container has no bare `python`). taskset is util-linux's,
# on every Linux machine; the bench tool runs on the Linux runner alone and pins its process tree with it.
SYSTEM = {"cargo", "bash", "git", "uv", "sh", "jq", "python3", "taskset"}


def manifest(path: Path, tools: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"[workspace.metadata.bin]\n{tools}\n")


def test_a_tool_two_products_declare_alike_is_refused(tmp_path) -> None:
    manifest(tmp_path / "projects/b/Cargo.toml", 'cargo-deny = { version = "0.20.2", locked = true }')
    manifest(tmp_path / "projects/a/Cargo.toml", 'cargo-deny = { version = "0.20.2", locked = true }')
    with pytest.raises(SystemExit):
        install.declared_crates(tmp_path, shared=[])


def test_a_tool_the_root_declares_is_refused_in_a_product(tmp_path) -> None:
    manifest(tmp_path / "projects/a/Cargo.toml", 'cargo-deny = { version = "0.20.2", locked = true }')
    with pytest.raises(SystemExit):
        install.declared_crates(tmp_path, shared=[install.Crate("cargo-deny", "0.20.2")])


def test_every_tool_is_declared_in_one_place() -> None:
    names = [crate.name for crate in [*install.ROOT_CRATES, *install.VERIFICATION_CRATES, *install.declared_crates()]]
    assert len(names) == len(set(names)), sorted(names)


def test_the_installed_crates_are_read_from_cargo(monkeypatch) -> None:
    listing = "cargo-deny v0.20.2:\n    cargo-deny\ntm v0.1.0 (/work/projects/tastemaker/cli):\n    tm\n"
    monkeypatch.setattr(install, "run", lambda *a, **k: subprocess.CompletedProcess(a, 0, listing, ""))
    assert install.installed_crates() == {
        "cargo-deny": ("0.20.2", ""),
        "tm": ("0.1.0", "/work/projects/tastemaker/cli"),
    }


def test_a_gh_extension_is_installed_pinned_only_when_missing_or_at_another_tag(monkeypatch) -> None:
    listing = "gh stack\tgithub/gh-stack\tv0.2.1\n"
    monkeypatch.setattr(install, "run", lambda *a, **k: subprocess.CompletedProcess(a, 0, listing, ""))
    assert install.installed_gh_extensions() == {"github/gh-stack": "v0.2.1"}
    calls = recorded(monkeypatch, 0)
    assert install.install_gh_extensions({"github/gh-stack": "v0.2.1"}) == []
    assert install.install_gh_extensions({}) == ["github/gh-stack@v0.2.1"]
    assert install.install_gh_extensions({"github/gh-stack": "v0.1.0"}) == ["github/gh-stack@v0.2.1"]
    assert calls == [
        ["gh", "extension", "install", "github/gh-stack", "--pin", "v0.2.1"],
        ["gh", "extension", "install", "github/gh-stack", "--pin", "v0.2.1", "--force"],
    ]


def test_a_crate_is_stale_when_missing_or_at_another_version() -> None:
    crate = install.Crate("cargo-deny", "0.20.2")
    assert install.stale_crate(crate, {}) == "not installed"
    assert install.stale_crate(crate, {"cargo-deny": ("0.19.0", "")}) == "installed 0.19.0, declared 0.20.2"
    assert install.stale_crate(crate, {"cargo-deny": ("0.20.2", "")}) is None


def test_a_caret_pin_is_met_by_any_version_it_allows() -> None:
    assert install.meets("0.1.7", "^0.1") and install.meets("0.1.0", "0.1")
    assert not install.meets("0.2.0", "^0.1") and not install.meets("0.0.9", "^0.1")
    assert install.meets("1.4.2", "^1.2") and not install.meets("2.0.0", "^1.2")
    assert install.meets("0.2.3", "0.2.3") and not install.meets("0.2.4", "0.2.3")
    crate = install.Crate("idiomatic-sh-asymptote", "^0.1")
    assert install.stale_crate(crate, {"idiomatic-sh-asymptote": ("0.1.9", "")}) is None
    assert install.stale_crate(crate, {"idiomatic-sh-asymptote": ("0.2.0", "")}) == "installed 0.2.0, declared ^0.1"


def test_asymptote_is_the_version_the_root_asymptote_toml_pins(tmp_path) -> None:
    (tmp_path / "asymptote.toml").write_text('asymptote = "9.9.9"\nmembers = ["projects/*"]\n')
    assert install.pinned("asymptote", tmp_path) == "9.9.9"
    (crate,) = [crate for crate in install.ROOT_CRATES if crate.name == "idiomatic-sh-asymptote"]
    assert (crate.version, crate.bins) == (install.pinned("asymptote"), ("asymptote",))
    assert "idiomatic-sh-asymptote" not in {crate.name for crate in install.declared_crates()}


def test_the_own_tools_are_their_published_releases_pinned_apart_from_their_workspaces() -> None:
    crates = {crate.name: crate for crate in [*install.ROOT_CRATES, *install.declared_crates()]}
    assert (crates["idiomatic-sh-tastemaker"].version, crates["idiomatic-sh-tastemaker"].bins) == (
        install.pinned("tastemaker"),
        ("tm",),
    )
    assert "idiomatic-sh-ryo" not in crates
    assert install.ARCHIVES["taplo"]["version"] == "0.10.0"
    assert install.ARCHIVES["betterleaks"]["version"] == "2.0.3"


def test_the_dylint_pin_is_read_from_the_file_that_holds_it() -> None:
    assert install.dylint_version() == tomllib.loads((ROOT / "tools/lints/Cargo.toml").read_text())["dependencies"][
        "dylint_linting"
    ].removeprefix("=")


def commands(tools: list[dict]) -> set[str]:
    return {tool[key][0] for tool in tools for key in ("run", "fix") if key in tool}


def test_every_command_a_check_runs_bare_is_installed_by_the_script() -> None:
    provided = (
        set(install.TOOLS)
        | set(install.ARCHIVES)
        | {bin for crate in [*install.ROOT_CRATES, *install.declared_crates()] for bin in (crate.bins or (crate.name,))}
    )
    for manifest_path in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        tools = tomllib.loads(manifest_path.read_text())["tools"]
        unknown = commands(tools) - provided - SYSTEM
        assert not unknown, f"{manifest_path.relative_to(ROOT)} runs {sorted(unknown)}, which nothing installs"


def test_no_check_names_a_version_or_a_launcher() -> None:
    for manifest_path in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        text = " ".join(
            " ".join(tool.get(key, []))
            for tool in tomllib.loads(manifest_path.read_text())["tools"]
            for key in ("run", "fix")
        )
        for pinned in ("==", "--from", "uvx", "cargo bin"):
            assert pinned not in text, f"{manifest_path.relative_to(ROOT)} names {pinned!r} in a run or fix line"


def test_a_tool_s_unavailable_machines_are_read_from_its_manifest(tmp_path) -> None:
    manifest(
        tmp_path / "projects/a/Cargo.toml",
        'tool = { version = "0.1.0", unavailable = { x86_64-unknown-linux-gnu = "no Linux archive" } }',
    )
    (crate,) = install.declared_crates(tmp_path, shared=[])
    assert crate.unavailable == {"x86_64-unknown-linux-gnu": "no Linux archive"}


def recorded(monkeypatch, returncode: int) -> list[list[str]]:
    calls: list[list[str]] = []

    def run(argv, check=True, capture=False):
        calls.append(argv)
        return subprocess.CompletedProcess(argv, returncode, "", "")

    monkeypatch.setattr(install, "run", run)
    return calls


def test_a_tool_is_installed_prebuilt_and_never_compiled(monkeypatch) -> None:
    calls = recorded(monkeypatch, 0)
    assert install.install_crate(install.Crate("cargo-deny", "0.20.2"), "x86_64-unknown-linux-gnu") == "prebuilt"
    (argv,) = calls
    assert argv[:2] == ["cargo", "binstall"] and argv[-1] == "cargo-deny@0.20.2"
    assert argv[argv.index("--disable-strategies") + 1] == "compile"


def test_a_missing_prebuilt_fails_the_install(monkeypatch) -> None:
    recorded(monkeypatch, 1)
    with pytest.raises(SystemExit):
        install.install_crate(install.Crate("cargo-deny", "0.20.2"), "x86_64-unknown-linux-gnu")


def test_a_tool_is_not_installed_on_a_machine_it_names_unavailable(monkeypatch) -> None:
    calls = recorded(monkeypatch, 0)
    crate = install.Crate("cargo-msrv", "0.19.6", unavailable={"aarch64-unknown-linux-gnu": "no aarch64 Linux archive"})
    assert install.install_crate(crate, "aarch64-unknown-linux-gnu") == "not installed: no aarch64 Linux archive"
    assert calls == []
    assert install.install_crate(crate, "x86_64-unknown-linux-gnu") == "prebuilt"


def test_no_tool_is_compiled_from_a_registry() -> None:
    source = (ROOT / "tools/install.py").read_text(encoding="utf-8")
    assert '"cargo", "install", "--locked", "--force", *options, "--version"' not in source


def test_every_unavailable_machine_gives_its_reason() -> None:
    for crate in [*install.ROOT_CRATES, *install.declared_crates()]:
        assert all(reason.strip() for reason in crate.unavailable.values()), crate.name


@pytest.mark.parametrize(
    ("host", "asset"),
    [
        ("x86_64-unknown-linux-gnu", "linux_x64.tar.gz"),
        ("aarch64-unknown-linux-gnu", "linux_arm64.tar.gz"),
        ("x86_64-apple-darwin", "darwin_x64.tar.gz"),
        ("aarch64-apple-darwin", "darwin_arm64.tar.gz"),
        ("x86_64-pc-windows-msvc", "windows_x64.zip"),
        ("aarch64-pc-windows-msvc", "windows_arm64.zip"),
    ],
)
def test_betterleaks_release_archives(host, asset) -> None:
    tool = install.ARCHIVES["betterleaks"]
    suffix, digest = tool["assets"][host]
    url = tool["url"].format(version=tool["version"], asset=suffix)
    assert url == f"https://github.com/betterleaks/betterleaks/releases/download/v2.0.3/betterleaks_2.0.3_{asset}"
    assert len(bytes.fromhex(digest)) == 32


def test_every_machine_the_checks_run_on_has_a_recorded_archive() -> None:
    for host in [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ]:
        assert len(install.BINSTALL["sha256"][install.binstall_asset(host)]) == 64
        for tool in install.ARCHIVES.values():
            assert len(tool["assets"][host][1]) == 64


@pytest.mark.parametrize(
    ("host", "digest"),
    [
        ("x86_64-unknown-linux-gnu", "4b3f16ecc0fb2062961848ec79443fe1a925be80b9d1f9a6985a4fbd839e357c"),
        ("aarch64-unknown-linux-gnu", "cacd62d3ca19167f6ab9a0aeb571bef7b1da368ef008817f3f40074ffa5aceb0"),
        ("x86_64-apple-darwin", "7120b3b0e8e61736a561d72049f2590baa6c19fddabea7b6f99325a008e48a98"),
        ("aarch64-apple-darwin", "6dc66b4708994e0fae454f290ec010cb54eb3e1d409580c1c4bd5e99aad0d2ab"),
        ("x86_64-pc-windows-msvc", "4a66f4175d9492f1b8912113713a4656521f90b9b3cd0189e2ce0f5ccd16ce7d"),
        ("aarch64-pc-windows-msvc", "04b9c9eb406089d13deebc0135dcb9f29acba52c201b78f8a4d11c93486d1e9d"),
    ],
)
def test_sccache_installs_the_pinned_nested_release_binary(host, digest, tmp_path, monkeypatch):
    import io
    import tarfile
    import zipfile

    windows = host.endswith("-windows-msvc")
    name = "sccache.exe" if windows else "sccache"
    directory = "sccache-v0.22.0-" + host.replace("-linux-gnu", "-linux-musl")
    asset = directory + (".zip" if windows else ".tar.gz")
    member = f"{directory}/{name}"
    packed = io.BytesIO()
    if windows:
        with zipfile.ZipFile(packed, "w") as archive:
            archive.writestr(member, b"cache")
    else:
        with tarfile.open(fileobj=packed, mode="w:gz") as archive:
            info = tarfile.TarInfo(member)
            info.size = len(b"cache")
            archive.addfile(info, io.BytesIO(b"cache"))

    def fetch(url, sha256):
        assert url == f"https://github.com/mozilla/sccache/releases/download/v0.22.0/{asset}"
        assert sha256 == digest
        return packed.getvalue()

    monkeypatch.setattr(install, "fetched", fetch)
    assert install.install_archive("sccache", host, tmp_path) == "prebuilt archive"
    binary = tmp_path / name
    assert binary.read_bytes() == b"cache"
    assert binary.stat().st_mode & 0o111
    monkeypatch.setattr(install, "run", lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "sccache 0.22.0\n"))
    assert install.install_archive("sccache", host, tmp_path) == "installed"


def test_local_install_bootstraps_sccache_before_building_unreleased_tools(tmp_path, monkeypatch):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.setenv("PATH", "")
    monkeypatch.delenv("GITHUB_PATH", raising=False)
    monkeypatch.setattr(install, "host_target", lambda: "x86_64-unknown-linux-gnu")
    monkeypatch.setattr(install, "tree_crates", dict)
    monkeypatch.setattr(install, "unreleased", lambda crate, tree: tmp_path)
    calls = []
    monkeypatch.setattr(install, "install_archive", lambda command, host, directory: calls.append(command))
    monkeypatch.setattr(install, "install_from_tree", lambda crate, directory: calls.append(crate.name))
    assert install.main(["--profile", "pr-perf"]) == 0
    assert calls == ["sccache", "idiomatic-sh-asymptote"]


def test_an_archive_s_executable_is_its_member_of_that_name_or_the_whole_of_a_gzip() -> None:
    import gzip
    import io
    import tarfile
    import zipfile

    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as archive:
        for member, body in (("LICENSE", b"license"), ("betterleaks", b"scanner")):
            info = tarfile.TarInfo(member)
            info.size = len(body)
            archive.addfile(info, io.BytesIO(body))
    assert install.unpacked(packed.getvalue(), "linux_x64.tar.gz", "betterleaks") == b"scanner"
    zipped = io.BytesIO()
    with zipfile.ZipFile(zipped, "w") as archive:
        archive.writestr("README.md", b"readme")
        archive.writestr("betterleaks.exe", b"scanner")
    assert install.unpacked(zipped.getvalue(), "windows_x64.zip", "betterleaks.exe") == b"scanner"
    assert install.unpacked(gzip.compress(b"taplo"), "linux-x86_64", "taplo") == b"taplo"
    with pytest.raises(KeyError):
        install.unpacked(packed.getvalue(), "linux_x64.tar.gz", "other")


def test_an_archive_tool_installs_the_member_it_names_for_the_machine(tmp_path, monkeypatch) -> None:
    import hashlib
    import io
    import tarfile

    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as archive:
        for member, body in (("oxlint", b"another"), ("oxlint-aarch64-unknown-linux-gnu", b"linter")):
            info = tarfile.TarInfo(member)
            info.size = len(body)
            archive.addfile(info, io.BytesIO(body))
    data = packed.getvalue()
    tool = {
        "version": "1.0.0",
        "url": "https://example.invalid/{version}/oxlint-{asset}",
        "member": "oxlint-{target}",
        "assets": {"aarch64-unknown-linux-gnu": ("aarch64-unknown-linux-gnu.tar.gz", hashlib.sha256(data).hexdigest())},
    }
    monkeypatch.setitem(install.ARCHIVES, "oxlint", tool)
    monkeypatch.setattr(install.urllib.request, "urlopen", lambda req: io.BytesIO(data))
    monkeypatch.setattr(install.os, "name", "posix")
    assert install.install_archive("oxlint", "aarch64-unknown-linux-gnu", tmp_path) == "prebuilt archive"
    assert (tmp_path / "oxlint").read_bytes() == b"linter"


def test_an_own_tool_is_kept_only_when_it_is_the_command_of_the_release_archive_its_sha256sums_names(
    tmp_path, monkeypatch
) -> None:
    import hashlib
    import io
    import tarfile

    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as archive:
        info = tarfile.TarInfo("asymptote")
        info.size = 7
        archive.addfile(info, io.BytesIO(b"release"))
    data = packed.getvalue()
    name = "idiomatic-sh-asymptote-x86_64-unknown-linux-gnu.tar.gz"
    files = {"SHA256SUMS": f"{hashlib.sha256(data).hexdigest()}  {name}\n".encode(), name: data}
    monkeypatch.setattr(
        install.urllib.request, "urlopen", lambda req: io.BytesIO(files[req.full_url.rsplit("/", 1)[1]])
    )
    monkeypatch.setattr(install.os, "name", "posix")
    crate = install.Crate("idiomatic-sh-asymptote", "0.1.1", bins=("asymptote",))
    (tmp_path / "asymptote").write_bytes(b"release")
    install.verify_release(crate, "x86_64-unknown-linux-gnu", tmp_path)
    (tmp_path / "asymptote").write_bytes(b"another")
    with pytest.raises(SystemExit):
        install.verify_release(crate, "x86_64-unknown-linux-gnu", tmp_path)
    files[name] = data + b"tampered"
    (tmp_path / "asymptote").write_bytes(b"release")
    with pytest.raises(SystemExit):
        install.verify_release(crate, "x86_64-unknown-linux-gnu", tmp_path)


PYTEST_LISTING = (
    "pytest v9.1.1 [with: pyyaml==6.0.3] [CPython 3.12.11]\n- py.test\n- pytest\n"
    "ruff v0.16.5 [CPython 3.13.5]\n- ruff\n"
)
PYTEST = {"package": "pytest", "version": "9.1.1", "python": "3.12", "with": ["pyyaml==6.0.3"]}


def test_a_python_tool_whose_with_list_changed_is_reinstalled(monkeypatch) -> None:
    listing = PYTEST_LISTING.replace("[with: pyyaml==6.0.3]", "[with: pyyaml==6.0.2]")
    monkeypatch.setattr(install, "run", lambda *a, **k: subprocess.CompletedProcess(a, 0, listing, ""))
    have = install.installed_python()
    assert install.stale_tool(PYTEST, have) == "installed with pyyaml==6.0.2, declared with pyyaml==6.0.3"
    assert install.stale_tool({"package": "ruff", "version": "0.16.5"}, have) is None


def test_a_python_tool_on_another_python_minor_is_reinstalled(monkeypatch) -> None:
    monkeypatch.setattr(
        install,
        "run",
        lambda *a, **k: subprocess.CompletedProcess(a, 0, PYTEST_LISTING.replace("3.12.11", "3.15.0rc2"), ""),
    )
    assert install.stale_tool(PYTEST, install.installed_python()) == "installed on Python 3.15, declared 3.12"
    monkeypatch.setattr(install, "run", lambda *a, **k: subprocess.CompletedProcess(a, 0, PYTEST_LISTING, ""))
    assert install.stale_tool(PYTEST, install.installed_python()) is None


def product(root: Path, name: str, version: str) -> Path:
    """A product workspace at `projects/<name>` whose `cli` member is the package `idiomatic-sh-<name>` at the workspace's `version`."""
    (root / f"projects/{name}/cli").mkdir(parents=True)
    (root / f"projects/{name}/Cargo.toml").write_text(
        f'[workspace]\nmembers = ["cli"]\n\n[workspace.package]\nversion = "{version}"\n'
    )
    (root / f"projects/{name}/cli/Cargo.toml").write_text(
        f'[package]\nname = "idiomatic-sh-{name}"\nversion.workspace = true\n'
    )
    return root / f"projects/{name}/cli"


def test_a_tool_pinned_at_its_own_unreleased_tree_version_is_built_from_the_tree(tmp_path, monkeypatch) -> None:
    cli = product(tmp_path, "asymptote", "0.1.3")
    tree = install.tree_crates(tmp_path)
    assert tree == {"idiomatic-sh-asymptote": (cli, "0.1.3")}
    released = {"idiomatic-sh-asymptote": {"0.1.1", "0.1.2"}}.get
    assert (
        install.unreleased(install.Crate("idiomatic-sh-asymptote", "0.1.3", bins=("asymptote",)), tree, released) == cli
    )
    calls = recorded(monkeypatch, 0)
    assert install.install_from_tree(install.Crate("idiomatic-sh-asymptote", "0.1.3"), cli) == f"built from {cli}"
    assert calls == [["cargo", "install", "--locked", "--force", "--path", str(cli)]]


def test_a_tool_pinned_at_a_published_or_another_version_is_the_published_release(tmp_path) -> None:
    tree = {"idiomatic-sh-tastemaker": (product(tmp_path, "tastemaker", "0.1.3"), "0.1.3")}
    released = {"idiomatic-sh-tastemaker": {"0.1.2", "0.1.3"}}.get
    assert install.unreleased(install.Crate("idiomatic-sh-tastemaker", "0.1.3"), tree, released) is None
    assert install.unreleased(install.Crate("idiomatic-sh-tastemaker", "0.1.2"), tree, released) is None
    assert install.unreleased(install.Crate("cargo-deny", "0.20.2"), tree, lambda name: set()) is None


def test_the_published_versions_are_read_from_the_crates_io_index(monkeypatch) -> None:
    import io
    import urllib.error

    asked: list[str] = []

    def urlopen(req):
        url = req.full_url
        assert req.get_header("User-agent") == install.USER_AGENT
        asked.append(url)
        if url.endswith("/absent-crate"):
            raise urllib.error.HTTPError(url, 404, "Not Found", {}, None)
        return io.BytesIO(
            b'{"name":"idiomatic-sh-asymptote","vers":"0.1.1"}\n{"name":"idiomatic-sh-asymptote","vers":"0.1.2"}\n'
        )

    monkeypatch.setattr(install.urllib.request, "urlopen", urlopen)
    assert install.published("idiomatic-sh-asymptote") == {"0.1.1", "0.1.2"}
    assert install.published("absent-crate") == set()
    assert install.published("abc") == {"0.1.1", "0.1.2"}
    assert asked == [
        "https://index.crates.io/id/io/idiomatic-sh-asymptote",
        "https://index.crates.io/ab/se/absent-crate",
        "https://index.crates.io/3/a/abc",
    ]


def test_every_own_tool_is_found_in_the_tree() -> None:
    tree = install.tree_crates()
    for crate in install.ROOT_CRATES:
        if crate.name.startswith(install.OURS):
            assert crate.name in tree, crate.name
    assert tree["idiomatic-sh-asymptote"][0] == ROOT / "projects/asymptote/cli"


def test_profiles_install_only_their_declared_subsets() -> None:
    pr = install.PROFILES["pull-request"]
    assert pr.crates == frozenset({"idiomatic-sh-asymptote"})
    assert pr.python_tools == frozenset({"cz"})
    assert not pr.archives and not pr.node_tools and not pr.gh_extensions and not pr.nightly

    root_prof = install.PROFILES["root"]
    assert root_prof.crates == frozenset({"idiomatic-sh-asymptote", "idiomatic-sh-tastemaker"})
    assert root_prof.archives == frozenset({"taplo", "betterleaks"})
    assert root_prof.python_tools == frozenset(
        {"yamllint", "ec", "typos", "actionlint", "zizmor", "shellcheck", "pytest", "cz"}
    )
    assert not root_prof.node_tools and not root_prof.gh_extensions and not root_prof.nightly

    pr_lint = install.PROFILES["pr-lint"]
    assert pr_lint.crates == frozenset({"idiomatic-sh-asymptote", "idiomatic-sh-tastemaker", "cargo-deny"})
    assert pr_lint.archives == {"sccache"}
    assert not pr_lint.python_tools and not pr_lint.node_tools and not pr_lint.gh_extensions and not pr_lint.nightly

    pr_dylint = install.PROFILES["pr-dylint"]
    assert pr_dylint.crates == frozenset({"idiomatic-sh-asymptote", "cargo-dylint", "dylint-link"})
    assert pr_dylint.archives == {"sccache"}
    assert (
        not pr_dylint.python_tools
        and not pr_dylint.node_tools
        and not pr_dylint.gh_extensions
        and not pr_dylint.nightly
    )
    assert {c.name for c in install.selected_crates(pr_dylint)} == {
        "idiomatic-sh-asymptote",
        "cargo-dylint",
        "dylint-link",
    }

    pr_rust = install.PROFILES["pr-rust"]
    assert pr_rust.crates == frozenset(
        {"idiomatic-sh-asymptote", "idiomatic-sh-tastemaker", "cargo-nextest", "cargo-deny", "clippy-sarif"}
    )
    assert pr_rust.archives == {"sccache"}
    assert not pr_rust.python_tools and not pr_rust.node_tools and not pr_rust.gh_extensions and not pr_rust.nightly
    assert install.PROFILES["full"].archives is None
    assert install.PROFILES["full"].nightly


@pytest.mark.parametrize(
    "profile, installed",
    [
        ("pr-crate", False),
        ("pr-tests", False),
        ("pr-cross", False),
        ("pr-cross-api", False),
        ("pr-cross-api", True),
    ],
)
def test_only_api_checks_install_the_pinned_nightly(profile, installed, tmp_path, monkeypatch) -> None:
    pin = tomllib.loads((ROOT / "projects/ryo/Cargo.toml").read_text())["workspace"]["metadata"]["api"]["nightly"]
    monkeypatch.setattr(install, "install_archive", lambda command, host, directory: "installed")
    monkeypatch.setenv("PRODUCT", "ryo")
    monkeypatch.delenv("API", raising=False)
    monkeypatch.setenv("PATH", str(tmp_path))
    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.delenv("GITHUB_PATH", raising=False)
    monkeypatch.setattr(install, "selected_crates", lambda profile: [])
    monkeypatch.setattr(install, "host_target", lambda: "x86_64-unknown-linux-gnu")
    calls = []

    def run(argv, capture=False):
        calls.append(argv)
        listing = f"{pin}-x86_64-unknown-linux-gnu\n" if installed else "stable-x86_64-unknown-linux-gnu\n"
        return subprocess.CompletedProcess(argv, 0, listing, "")

    monkeypatch.setattr(install, "run", run)
    assert install.main(["--profile", profile, "--no-build"]) == 0
    expected = [["rustup", "toolchain", "list"]] if profile == "pr-cross-api" else []
    if profile == "pr-cross-api" and not installed:
        expected.append(["rustup", "toolchain", "install", pin, "--profile", "minimal"])
    assert calls == expected


def test_no_build_bans_compiling_from_tree_and_fails_fast_without_release(tmp_path, monkeypatch) -> None:
    import urllib.error

    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.setattr(install, "host_target", lambda: "x86_64-unknown-linux-gnu")
    monkeypatch.setattr(install, "installed_python", lambda: {"commitizen": ("4.17.0", frozenset(), "3.12")})
    built_calls: list[str] = []
    monkeypatch.setattr(install, "install_from_tree", lambda crate, directory: built_calls.append(crate.name))

    def missing_release(req):
        raise urllib.error.HTTPError(req.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(install.urllib.request, "urlopen", missing_release)
    with pytest.raises(SystemExit, match="has no verified GitHub Release archive"):
        install.main(["--profile", "pull-request", "--no-build"])
    assert built_calls == []


def test_host_target_works_without_rustc(monkeypatch) -> None:
    monkeypatch.setattr(install.shutil, "which", lambda cmd: None)
    monkeypatch.setattr(install.platform, "system", lambda: "Linux")
    monkeypatch.setattr(install.platform, "machine", lambda: "x86_64")
    assert install.host_target() == "x86_64-unknown-linux-gnu"
    monkeypatch.setattr(install.platform, "machine", lambda: "aarch64")
    assert install.host_target() == "aarch64-unknown-linux-gnu"


def test_install_own_release_verifies_sha256sums_without_cargo(tmp_path, monkeypatch) -> None:
    import hashlib
    import io
    import tarfile

    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as archive:
        info = tarfile.TarInfo("asymptote")
        info.size = 7
        archive.addfile(info, io.BytesIO(b"release"))
    data = packed.getvalue()
    name = "idiomatic-sh-asymptote-x86_64-unknown-linux-gnu.tar.gz"
    files = {"SHA256SUMS": f"{hashlib.sha256(data).hexdigest()}  {name}\n".encode(), name: data}
    monkeypatch.setattr(
        install.urllib.request, "urlopen", lambda req: io.BytesIO(files[req.full_url.rsplit("/", 1)[1]])
    )
    monkeypatch.setattr(install.os, "name", "posix")
    crate = install.Crate("idiomatic-sh-asymptote", "0.2.0", bins=("asymptote",))
    assert install.install_own_release(crate, "x86_64-unknown-linux-gnu", tmp_path) == "prebuilt release"
    assert (tmp_path / "asymptote").read_bytes() == b"release"


def test_own_bin_installed_matches_binary_version_token_only(tmp_path, monkeypatch) -> None:
    tm = tmp_path / "tm"
    tm.write_text("#!/bin/sh\n")
    tm.chmod(0o755)
    # Parenthesized language versions (0.2.0) must NEVER satisfy a crate version check for tm 0.2.0 when tm itself is 0.1.4!
    monkeypatch.setattr(
        install,
        "run",
        lambda *a, **k: subprocess.CompletedProcess(a, 0, "tm 0.1.4 (css 0.2.0, rust 0.2.0)\n", ""),
    )
    assert install.own_bin_installed(install.Crate("idiomatic-sh-tastemaker", "0.1.4", bins=("tm",)), tmp_path)
    assert not install.own_bin_installed(install.Crate("idiomatic-sh-tastemaker", "0.2.0", bins=("tm",)), tmp_path)


def test_open_url_retries_transient_503_with_user_agent(monkeypatch) -> None:
    import io
    import urllib.error

    calls: list[str] = []
    monkeypatch.setattr(install.time, "sleep", lambda _: None)

    def flaky(req):
        calls.append(req.get_header("User-agent"))
        if len(calls) < 2:
            raise urllib.error.HTTPError(req.full_url, 503, "Service Unavailable", {}, None)
        return io.BytesIO(b"ok")

    monkeypatch.setattr(install.urllib.request, "urlopen", flaky)
    with install.open_url("https://example.test/file") as resp:
        assert resp.read() == b"ok"
    assert calls == [install.USER_AGENT, install.USER_AGENT]


def test_isolated_instrumentation_check_refuses_cargo_install_without_nightly_flag() -> None:
    source = (ROOT / "tools/perf/instrumentation/interface/checks/isolated.py").read_text(encoding="utf-8")
    assert "--allow-nightly-build" in source
    assert "if not args.allow_nightly_build:" in source


@pytest.mark.parametrize(
    ("profile", "tools", "nightly"),
    [
        ("pr-crate", {"cargo-nextest"}, False),
        ("pr-cross", {"cargo-nextest"}, False),
        ("pr-cross-api", {"cargo-nextest", "cargo-semver-checks", "cargo-public-api"}, True),
        ("pr-tests", {"hyperfine"}, False),
        ("pr-coverage", {"cargo-nextest", "cargo-llvm-cov"}, False),
        ("pr-gates", {"cargo-hack", "clippy-sarif"}, False),
        ("pr-msrv", {"cargo-msrv"}, False),
        ("pr-perf", set(), False),
    ],
)
def test_merge_gate_installs_only_the_selected_tools(profile, tools, nightly):
    selected = install.PROFILES[profile]
    assert {crate.name for crate in install.selected_crates(selected)} == {"idiomatic-sh-asymptote"} | tools
    assert selected.nightly is nightly
    assert selected.archives == {"sccache"}
    assert not selected.python_tools
    assert not selected.node_tools and not selected.gh_extensions


@pytest.mark.parametrize(("api", "expected"), [("false", "pr-cross"), ("true", "pr-cross-api")])
def test_cross_installer_adds_api_tools_only_when_requested(api, expected, tmp_path, monkeypatch):
    selected = []
    monkeypatch.setattr(install, "install_archive", lambda command, host, directory: "installed")
    monkeypatch.setenv("API", api)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.setenv("PATH", str(tmp_path))
    monkeypatch.delenv("GITHUB_PATH", raising=False)
    monkeypatch.setattr(install, "host_target", lambda: "aarch64-apple-darwin")

    def crates(profile):
        selected.append(profile)
        return []

    def run(argv, capture=False):
        assert argv == ["rustup", "toolchain", "list"]
        return subprocess.CompletedProcess(argv, 0, install.nightly(), "")

    monkeypatch.setattr(install, "selected_crates", crates)
    monkeypatch.setattr(install, "run", run)
    assert install.main(["--profile", "pr-cross", "--no-build"]) == 0
    assert selected == [install.PROFILES[expected]]


# Indirect executables used by wrappers, Cargo plugins and benches. Require an
# explicit dependency review for every new shell or Python wrapper.
WRAPPERS = {
    "betterleaks": {"betterleaks"},
    "cargo-deny": {"cargo-deny"},
    "merge-conflict": {"git"},
    "snapshot-machine-paths": {"git"},
    "shellcheck": {"git", "shellcheck"},
    "commitizen": {"uv", "git", "cz"},
    "betterleaks-commits": {"git", "betterleaks"},
    "ci-tests": {"pytest", "cz", "git", "cargo", "betterleaks", "asymptote"},
    "cargo-clippy": {"cargo", "python3", "clippy-sarif"},
    "cargo-clippy-default": {"cargo", "python3", "clippy-sarif"},
    "sdk-api": {"cargo", "git", "cargo-public-api", "cargo-semver-checks"},
    "memory": {"cargo", "python3"},
    "memory-allocation": {"cargo", "python3"},
    "table/allocations": {"cargo", "python3"},
    "relations/allocations": {"cargo", "python3"},
    "operators/allocations": {"cargo", "python3"},
    "ryoql/allocations": {"cargo", "python3"},
    "plan/allocations": {"cargo", "python3"},
    "language/allocations": {"cargo", "python3"},
    "check-e2e-gate": {"cargo"},
    "torture-and-edge-gate": {"cargo"},
    "e2e-bmf-ratchet": {"cargo"},
    "component-timings": {"git", "cargo"},
    "check-all-targets": {"cargo"},
    "test-default": {"cargo", "cargo-nextest"},
    "coverage": {"cargo", "cargo-llvm-cov", "cargo-nextest"},
    "cargo-hack": {"cargo", "cargo-hack"},
    "test-bdd": {"cargo"},
    "test-benches": {"cargo"},
    "test-operators-doc": {"cargo"},
    "check-instrumentation": {"cargo"},
    "cargo-dylint": {"cargo", "jq", "cargo-dylint", "dylint-link"},
    "smoke": {"cargo", "uv"},
    "fresh-resolution": {"cargo", "jq"},
}


def required_binaries(tool: dict) -> set[str]:
    command, *args = tool["run"]
    required = {command}
    if command in {"bash", "python3", "uv"}:
        required.update(WRAPPERS[tool["id"]])
    if command == "cargo":
        if args[0].startswith("+"):
            args = args[1:]
        if args[0] not in {"test", "bench", "clippy", "fmt", "run", "doc", "check"}:
            required.add(f"cargo-{args[0]}")
        if args[:2] == ["llvm-cov", "nextest"]:
            required.add("cargo-nextest")
        if args[0] == "bench" and "--bench" in args and args[args.index("--bench") + 1] == "memory":
            required.update({"hyperfine", "taskset", "python3", "git", "sh"})
    return required


def check_selections(planner, name, product, profile, groups, job):
    if name == "check-cross-os":
        return [(profile, "cross-os")]
    if name == "cross-os":
        # Exercise the API-enabled macOS row even before a workspace opts in.
        return [(profile, "cross-os"), (profile + "-api", "cross-os,api")]
    if name == "check-perf":
        return [(profile, "pr-perf"), (profile, "pr-perf-main")]
    if name == "check-gates":
        return [(profile, suite) for suite in job["strategy"]["matrix"]["suite"]]
    if name in {"check-tests", "crate"}:
        plan = planner.run(Request("workflow_dispatch", product))
        if name == "crate":
            return [(profile, row["groups"] + ",test-benches,test-bdd") for row in plan.shards()]
        return [(profile, row["suite"]) for row in planner.release_test_rows(plan)]
    return [(profile, groups)]


def provided_binaries(profile: str) -> set[str]:
    config = install.PROFILES[profile]
    targets = {
        "pr-cross": {"aarch64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-pc-windows-msvc"},
        "pr-cross-api": {"aarch64-apple-darwin"},
    }.get(profile, {"x86_64-unknown-linux-gnu"})
    return (
        SYSTEM
        | config.archives
        | config.python_tools
        | {
            binary
            for crate in install.selected_crates(config)
            if targets.isdisjoint(crate.unavailable)
            for binary in (crate.bins or (crate.name,))
        }
    )


def test_check_profiles_provide_every_binary_in_their_asymptote_groups() -> None:
    jobs = yaml.safe_load((ROOT / ".github/workflows/check.yml").read_text())["jobs"]
    jobs["cross-os"] = yaml.safe_load((ROOT / ".github/workflows/nightly.yml").read_text())["jobs"]["cross-os"]
    planner = composition.build_changes()
    for name, job in jobs.items():
        checks = [step["run"] for step in job["steps"] if " suite --hosted" in step.get("run", "")]
        if not checks:
            continue
        (check,) = checks
        (script,) = [step["run"] for step in job["steps"] if "tools/install.py" in step.get("run", "")]
        args = shlex.split(script)
        profile = args[args.index("--profile") + 1]
        groups = check.split("--groups ")[1]
        owners = ("",) if "--root . " in check else PERF_PRODUCTS if name == "check-perf" else PRODUCTS
        for product in owners:
            directory = ROOT / "projects" / product if product else ROOT
            tools = tomllib.loads((directory / "asymptote.toml").read_text())["tools"]
            for selected, group_list in check_selections(planner, name, product, profile, groups, job):
                provided = provided_binaries(selected)
                assert "asymptote" in provided
                groups_to_run = (
                    group
                    for concept in group_list.split(",")
                    for group in selector(Suite(str(directory), concept, False, True, False, None)).split(",")
                )
                for group in groups_to_run:
                    members = [tool for tool in tools if group in tool["groups"]]
                    assert members, (name, product, group)
                    for tool in members:
                        missing = required_binaries(tool) - provided
                        assert not missing, (name, selected, product, group, tool["id"], missing)


@pytest.mark.parametrize(
    ("profile", "crate", "version"),
    [
        ("model-check", "kani-verifier", "0.68.0"),
        ("fuzz", "cargo-fuzz", "0.13.2"),
    ],
)
def test_verification_profiles_install_only_the_pinned_tools(monkeypatch, tmp_path, profile, crate, version):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("MODEL_CHECK_HOME", "~/model-check")
    monkeypatch.setenv("KANI_HOME", str(tmp_path / "default"))
    monkeypatch.delenv("GITHUB_PATH", raising=False)
    host = "x86_64-unknown-linux-gnu"
    monkeypatch.setattr(install, "host_target", lambda: host)
    monkeypatch.setattr(install, "install_archive", lambda *args: "installed")
    monkeypatch.setattr(install, "install_own_release", lambda *args: "installed")
    monkeypatch.setattr(install, "binstall_installed", lambda: install.BINSTALL["version"])
    monkeypatch.setattr(install, "installed_crates", dict)
    calls = recorded(monkeypatch, 0)
    assert install.main(["--profile", profile, "--no-build"]) == 0
    binary, *setup = calls
    assert binary[:2] == ["cargo", "binstall"]
    assert binary[-1] == f"{crate}@{version}"
    assert binary[binary.index("--disable-strategies") + 1] == "compile"
    assert binary[binary.index("--targets") + 1] == host
    if profile == "model-check":
        assert os.environ["KANI_HOME"] == str(tmp_path / "model-check")
        assert setup == [["cargo", "kani", "setup"]]
    else:
        assert setup == [
            ["rustup", "toolchain", "list"],
            ["rustup", "toolchain", "install", install.nightly(), "--profile", "minimal"],
        ]
    for name, other in install.PROFILES.items():
        if name != profile:
            assert crate not in {tool.name for tool in install.selected_crates(other)}


def test_kani_setup_repairs_partial_bundles_and_restores_missing_toolchains(monkeypatch, tmp_path):
    monkeypatch.delenv("MODEL_CHECK_HOME", raising=False)
    monkeypatch.setenv("KANI_HOME", str(tmp_path))
    bundle = tmp_path / "kani-1.2.3"
    bundle.mkdir()
    (bundle / "rust-toolchain-version").write_text("nightly-2026-08-21-x86_64-unknown-linux-gnu\n")
    calls = recorded(monkeypatch, 0)
    install.setup_kani("1.2.3")
    assert calls == [["cargo", "kani", "setup"]]
    toolchain = tmp_path / "rustup-toolchain"
    (bundle / "toolchain").symlink_to(toolchain, target_is_directory=True)
    calls.clear()
    install.setup_kani("1.2.3")
    assert calls == [["rustup", "toolchain", "install", "nightly-2026-08-21-x86_64-unknown-linux-gnu"]]
    toolchain.mkdir()
    calls.clear()
    install.setup_kani("1.2.3")
    assert calls == []


def test_cpu_instruction_profile_sets_up_valgrind(monkeypatch, tmp_path):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path))
    monkeypatch.delenv("GITHUB_PATH", raising=False)
    monkeypatch.setattr(install, "host_target", lambda: "aarch64-unknown-linux-gnu")
    monkeypatch.setattr(install, "install_archive", lambda *args: "installed")
    monkeypatch.setattr(install, "install_own_release", lambda *args: "installed")
    monkeypatch.setattr(install.shutil, "which", lambda name: None)
    calls = recorded(monkeypatch, 0)
    assert install.main(["--profile", "cpu-instructions", "--no-build"]) == 0
    assert calls == [
        ["sudo", "apt-get", "update"],
        ["sudo", "apt-get", "install", "-y", "--no-install-recommends", "valgrind"],
    ]
