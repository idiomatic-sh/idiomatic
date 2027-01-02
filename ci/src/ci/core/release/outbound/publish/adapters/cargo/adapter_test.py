"""What the cargo adapter of `publish` promises beside the port's contract, proven
without running the tool it wraps, and the order it publishes in, proven over this
repository's own Cargo metadata."""

from __future__ import annotations

import dataclasses
import io
import json
import subprocess
import tarfile
import urllib.error
import urllib.request
from contextlib import contextmanager
from datetime import UTC, datetime
from pathlib import Path
from types import SimpleNamespace

import pytest
from ci.core.release.domain.publish.service import publishable_to_registry
from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.adapters.cargo import _validate, adapter
from ci.core.release.outbound.publish.adapters.cargo import factory as publish_factory
from ci.core.release.outbound.publish.adapters.cargo.adapter import (
    DEFAULT_WAIT_SECONDS,
    MAX_CRATE_TARBALL_BYTES,
    MAX_UPLOAD_METADATA_BYTES,
    cargo_metadata,
    cargo_publish,
    owned,
    patches,
    publication_order,
    rate_limit_wait,
    validate_publish_metadata,
)
from ci.core.release.outbound.publish.fixtures import contract
from ci.core.release.outbound.registry.adapters.crates_io import adapter as crates_io_adapter
from ci.core.release.outbound.registry.adapters.crates_io import factory as registry_factory
from ci.core.release.outbound.registry.fixtures.fake import FakeRegistry

ROOT = Path(__file__).resolve().parents[9]


def dependency(
    name: str, kind: str | None = None, req: str = "^1.0.0", path: bool | str = True, **extra: object
) -> dict:
    return {
        "name": name,
        "kind": kind,
        "req": req,
        "optional": False,
        "target": None,
        "path": path if isinstance(path, str) else (f"/checkout/{name}" if path else None),
        **extra,
    }


def package(
    name: str,
    *dependencies: dict,
    version: str = "1.0.0",
    pkg_id: str | None = None,
    manifest_path: str | None = None,
    publish: list[str] | None = None,
    source: str | None = None,
    keywords: list[str] | None = None,
    categories: list[str] | None = None,
    description: str | None = "Demo crate.",
    license: str | None = "MIT",
    repository: str | None = "https://github.com/idiomatic-sh/idiomatic",
) -> dict:
    return {
        "id": pkg_id or f"path+file:///checkout/{name}#{name}@{version}",
        "name": name,
        "version": version,
        "source": source,
        "publish": publish,
        "manifest_path": manifest_path or f"/checkout/{name}/Cargo.toml",
        "dependencies": list(dependencies),
        "targets": [{"name": name.replace("-", "_"), "kind": ["lib"]}],
        "features": {},
        "badges": {},
        "links": None,
        "keywords": [] if keywords is None else keywords,
        "categories": [] if categories is None else categories,
        "description": description,
        "license": license,
        "license_file": None,
        "repository": repository,
        "homepage": None,
        "documentation": None,
        "readme": None,
    }


def make_metadata(
    packages: list[dict], *, workspace_members: list[str] | None = None, resolve_nodes: list[dict] | None = None
) -> dict:
    members = (
        [each["id"] for each in packages if each["source"] is None] if workspace_members is None else workspace_members
    )
    if resolve_nodes is None:
        by_name = {each["name"]: each["id"] for each in packages}
        nodes = []
        for each in packages:
            edges: dict[tuple[str, str], list[dict]] = {}
            for dep in each["dependencies"]:
                dep_id = by_name.get(dep["name"])
                if dep_id is not None:
                    extern = (dep.get("rename") or dep["name"]).replace("-", "_")
                    edges.setdefault((dep_id, extern), []).append({"kind": dep["kind"], "target": dep.get("target")})
            nodes.append(
                {
                    "id": each["id"],
                    "deps": [{"pkg": pid, "name": ext, "dep_kinds": kinds} for (pid, ext), kinds in edges.items()],
                }
            )
    else:
        nodes = resolve_nodes
    return {
        "workspace_root": "/checkout",
        "target_directory": "/checkout/target",
        "workspace_members": members,
        "packages": packages,
        "resolve": {"nodes": nodes},
    }


def names(order: list[dict]) -> list[str]:
    return [each["name"] for each in order]


def default_registry(
    *,
    versions: set[tuple[str, str]] | None = None,
    registered: set[str] | None = None,
    yanked: set[tuple[str, str]] | None = None,
) -> FakeRegistry:
    return FakeRegistry(
        SimpleNamespace(calls=[]),
        versions=set() if versions is None else versions,
        registered={"base", "core", "language", "cli"} if registered is None else registered,
        yanked=yanked,
    )


METADATA = make_metadata(
    [
        package("cli", dependency("core"), dependency("language", None), dependency("serde", path=False)),
        package("core", dependency("base"), dependency("core", "dev", "*")),
        package("base"),
        package("language", dependency("base")),
        package("unused", dependency("base"), publish=[]),
        package("serde", source="registry+https://github.com/rust-lang/crates.io-index"),
    ]
)


def test_the_dependencies_come_before_the_package_that_needs_them() -> None:
    assert names(publication_order(METADATA, "cli")) == ["base", "core", "language", "cli"]


def test_unpublishable_siblings_are_excluded_while_publishable_sibling_edges_are_included() -> None:
    assert "unused" not in names(publication_order(METADATA, "cli"))
    with_sdk = make_metadata([*METADATA["packages"], package("sdk", dependency("core"))])
    assert names(publication_order(with_sdk, "cli")) == ["base", "core", "language", "sdk", "cli"]


def test_same_name_foreign_package_does_not_overwrite_owned_member() -> None:
    a_pkg = package("a", dependency("b", req="^1.0.0", path="/ws/b"), manifest_path="/ws/a/Cargo.toml")
    b_owned = package("b", version="1.0.0", pkg_id="path+file:///ws/b#b@1.0.0", manifest_path="/ws/b/Cargo.toml")
    b_foreign = package(
        "b", version="2.0.0", pkg_id="path+file:///foreign/b#b@2.0.0", manifest_path="/foreign/b/Cargo.toml"
    )
    meta = make_metadata(
        [b_owned, b_foreign, a_pkg],
        workspace_members=[a_pkg["id"], b_owned["id"]],
        resolve_nodes=[
            {"id": a_pkg["id"], "deps": [{"pkg": b_owned["id"], "name": "b", "dep_kinds": [{"kind": None}]}]},
            {"id": b_owned["id"], "deps": []},
            {"id": b_foreign["id"], "deps": []},
        ],
    )
    assert [(each["name"], each["version"]) for each in publication_order(meta, "a")] == [
        ("b", "1.0.0"),
        ("a", "1.0.0"),
    ]
    rev = dict(meta, packages=list(reversed(meta["packages"])))
    assert [(each["name"], each["version"]) for each in publication_order(rev, "a")] == [("b", "1.0.0"), ("a", "1.0.0")]
    with pytest.raises(RuntimeError, match="duplicate crate name 'b'"):
        patches([b_owned, b_foreign])


def test_dev_dep_identity_does_not_retain_stripped_local_crate_via_renamed_registry_dep() -> None:
    """A renamed registry `helper@1` dev-dep MUST NOT retain a stripped local `helper@2` path dev-dep."""
    reg_helper = package(
        "helper",
        version="1.0.0",
        pkg_id="registry+https://github.com/rust-lang/crates.io-index#helper@1.0.0",
        source="registry+https://github.com/rust-lang/crates.io-index",
    )
    local_helper = package(
        "helper", version="2.0.0", pkg_id="path+file:///ws/helper#helper@2.0.0", manifest_path="/ws/helper/Cargo.toml"
    )
    app = package(
        "app",
        dependency("helper", kind="dev", req="^1.0", path=False, rename="reg_helper"),
        dependency("helper", kind="dev", req="*", path="/ws/helper"),
        manifest_path="/ws/app/Cargo.toml",
    )
    meta = make_metadata(
        [app, reg_helper, local_helper],
        workspace_members=[app["id"]],
        resolve_nodes=[
            {
                "id": app["id"],
                "deps": [
                    {"pkg": reg_helper["id"], "name": "reg_helper", "dep_kinds": [{"kind": "dev", "target": None}]},
                    {"pkg": local_helper["id"], "name": "helper", "dep_kinds": [{"kind": "dev", "target": None}]},
                ],
            },
            {"id": reg_helper["id"], "deps": []},
            {"id": local_helper["id"], "deps": []},
        ],
    )
    assert names(publication_order(meta, "app")) == ["app"]

    # Patched versioned dev-dep resolving to a local package with custom `[lib] name = "ryo"` IS retained!
    sdk_pkg = dict(
        package(
            "idiomatic-sh-ryo-sdk",
            version="0.5.0",
            pkg_id="path+file:///ws/sdk#idiomatic-sh-ryo-sdk@0.5.0",
            manifest_path="/ws/sdk/Cargo.toml",
        ),
        targets=[{"name": "ryo", "kind": ["lib"]}],
    )
    consumer = package(
        "app",
        dependency("idiomatic-sh-ryo-sdk", kind="dev", req="^0.5.0", path=False),
        manifest_path="/ws/app/Cargo.toml",
    )
    sdk_meta = make_metadata(
        [consumer, sdk_pkg],
        workspace_members=[consumer["id"]],
        resolve_nodes=[
            {
                "id": consumer["id"],
                "deps": [{"pkg": sdk_pkg["id"], "name": "ryo", "dep_kinds": [{"kind": "dev", "target": None}]}],
            },
            {"id": sdk_pkg["id"], "deps": []},
        ],
    )
    assert names(publication_order(sdk_meta, "app")) == ["idiomatic-sh-ryo-sdk", "app"]

    # Missing `targets` or absent library target MUST fail loudly instead of silently dropping the dependency!
    no_targets = {k: v for k, v in sdk_pkg.items() if k != "targets"}
    with pytest.raises(TypeError, match="omitted 'targets'"):
        publication_order(dict(sdk_meta, packages=[consumer, no_targets]), "app")
    bin_only = dict(sdk_pkg, targets=[{"name": "ryo", "kind": ["bin"]}])
    with pytest.raises(RuntimeError, match="no library target"):
        publication_order(dict(sdk_meta, packages=[consumer, bin_only]), "app")


def test_real_cargo_workspace_discovers_inactive_optional_local_dependency(tmp_path: Path, monkeypatch) -> None:
    """Distinguishing oracle: default-feature metadata omits a patched optional dep while `--all-features` resolves it."""
    monkeypatch.setenv("RUSTC_WRAPPER", "")
    ext = tmp_path / "ext_opt"
    ws = tmp_path / "ws"
    (ext / "src").mkdir(parents=True)
    (ext / "src" / "lib.rs").write_text("pub fn f() {}\n", encoding="utf-8")
    (ext / "Cargo.toml").write_text(
        '[package]\nname = "ext_opt"\nversion = "0.1.0"\nedition = "2024"\n', encoding="utf-8"
    )
    (ws / "app" / "src").mkdir(parents=True)
    (ws / "app" / "src" / "lib.rs").write_text("pub fn g() {}\n", encoding="utf-8")
    (ws / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["app"]\nresolver = "3"\n\n[patch.crates-io]\next_opt = { path = "../ext_opt" }\n',
        encoding="utf-8",
    )
    (ws / "app" / "Cargo.toml").write_text(
        '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2024"\n\n'
        '[dependencies]\next_opt = { version = "0.1.0", optional = true }\n\n'
        '[features]\ndefault = []\nextra = ["dep:ext_opt"]\n',
        encoding="utf-8",
    )
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=ws, check=True, capture_output=True)

    # Without `--all-features`, Cargo omits the inactive optional edge and `publication_order` cannot see `ext_opt`.
    default_meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", str(ws / "Cargo.toml")],
            cwd=ws,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
    )
    default_nodes = {n["id"]: n for n in default_meta["resolve"]["nodes"]}
    app_id = next(p["id"] for p in default_meta["packages"] if p["name"] == "app")
    assert not any("ext_opt" in e["pkg"] for e in default_nodes[app_id]["deps"])
    assert names(publication_order(default_meta, "app")) == ["app"]

    # Production `cargo_metadata` (`--all-features`) resolves the optional edge and orders `ext_opt` before `app`.
    all_meta = cargo_metadata(ws / "Cargo.toml")
    all_nodes = {n["id"]: n for n in all_meta["resolve"]["nodes"]}
    assert any("ext_opt" in e["pkg"] for e in all_nodes[app_id]["deps"])
    assert names(publication_order(all_meta, "app")) == ["ext_opt", "app"]

    # Missing explicit path dep in metadata fails loudly.
    bad_path = package("cli", dependency("ghost", path="/missing/ghost"))
    with pytest.raises(RuntimeError, match="path dep 'ghost'"):
        publication_order(
            make_metadata(
                [bad_path], workspace_members=[bad_path["id"]], resolve_nodes=[{"id": bad_path["id"], "deps": []}]
            ),
            "cli",
        )


def test_missing_or_unresolved_workspace_members_fails_loudly() -> None:
    with pytest.raises(RuntimeError, match="workspace_members"):
        publication_order({"packages": [package("cli")]}, "cli")
    with pytest.raises(RuntimeError, match="workspace_members"):
        publication_order({"workspace_members": [], "packages": [package("cli")]}, "cli")
    with pytest.raises(RuntimeError, match="unresolved"):
        publication_order({"workspace_members": ["ghost#1.0.0"], "packages": [package("cli")]}, "cli")


def test_ordering_invariants_patches_and_publish_command() -> None:
    assert "serde" not in names(publication_order(METADATA, "cli"))
    patched = make_metadata([package("cli", dependency("sdk", path=False)), package("sdk")])
    assert names(publication_order(patched, "cli")) == ["sdk", "cli"]
    a_kept, a_stripped = package("a", dependency("b", "dev", "^1.0.0")), package("a", dependency("b", "dev", "*"))
    assert names(publication_order(make_metadata([a_kept, package("b")], workspace_members=[a_kept["id"]]), "a")) == [
        "b",
        "a",
    ]
    assert names(
        publication_order(make_metadata([a_stripped, package("b")], workspace_members=[a_stripped["id"]]), "a")
    ) == ["a"]
    assert publication_order(make_metadata(list(reversed(METADATA["packages"]))), "cli") == publication_order(
        METADATA, "cli"
    )
    with pytest.raises(ValueError, match="b is needed by a and is not crates.io-publishable"):
        publication_order(make_metadata([package("a", dependency("b")), package("b", publish=[])]), "a")
    with pytest.raises(ValueError, match="b is needed by a and is not crates.io-publishable"):
        publication_order(make_metadata([package("a", dependency("b")), package("b", publish=["private"])]), "a")
    alt_meta = make_metadata([package("a"), package("alt", publish=["private"]), package("cio", publish=["crates-io"])])
    assert names(publication_order(alt_meta, "a")) == ["cio", "a"]
    with pytest.raises(ValueError, match="cycle"):
        publication_order(make_metadata([package("a", dependency("b")), package("b", dependency("a"))]), "a")
    assert patches([package("a"), package("b")]) == (
        '[patch.crates-io]\n"a" = { path = "/checkout/a" }\n"b" = { path = "/checkout/b" }\n'
    )
    each = package("a")
    base_cmd = ["cargo", "publish", "--locked", "--registry", "crates-io", "--manifest-path", "/checkout/a/Cargo.toml"]
    assert cargo_publish(each, True, Path("p.toml")) == [*base_cmd, "--dry-run", "--config", "p.toml"]
    assert cargo_publish(each, False, Path("p.toml")) == base_cmd


PRODUCT = Product("demo", "cli", "1.0.0", "MIT", "", True, "demo", ())


class Cargo:
    """The two programs the adapter runs, backed by real minimal manifests under `checkout_dir`."""

    def __init__(self, checkout_dir: Path, target_dir: Path) -> None:
        self.checkout_dir = checkout_dir
        self.target_dir = target_dir
        self.metadata_cwds: list[Path | None] = []
        self.publishes: list[list[str]] = []
        self.patch_contents: list[str] = []
        self.fail_on: dict[tuple[str, bool], tuple[int, str]] = {}
        self.fail_dry_run_without_patch: set[str] = set()
        self.tarball_sizes: dict[str, int] = {}
        self.tarball_omit_cargo_toml: set[str] = set()
        self.tarball_cargo_toml: dict[str, bytes] = {}
        self.tarball_extra_entries: dict[str, list[tuple[str, bytes, bytes]]] = {}
        self.refusals: list[tuple[int, str]] = []
        self.version_override: str | None = None

    def _materialize_metadata(self) -> dict:
        pkgs = []
        for raw in METADATA["packages"]:
            pkg = dict(raw)
            if self.version_override and pkg["source"] is None:
                pkg["version"] = self.version_override
            if pkg["source"] is None:
                manifest = self.checkout_dir / pkg["name"] / "Cargo.toml"
                manifest.parent.mkdir(parents=True, exist_ok=True)
                if not manifest.is_file():
                    manifest.write_text(
                        f'[package]\nname = "{pkg["name"]}"\nversion = "{pkg["version"]}"\n', encoding="utf-8"
                    )
                pkg["manifest_path"] = str(manifest)
                pkg["dependencies"] = [
                    dict(d, path=str(self.checkout_dir / d["name"])) if d.get("path") else dict(d)
                    for d in pkg["dependencies"]
                ]
            pkgs.append(pkg)
        return dict(METADATA, target_directory=str(self.target_dir), packages=pkgs)

    def _write_archive(self, crate: str) -> None:
        ver = self.version_override or "1.0.0"
        pkg_dir = self.target_dir / "package" / "tmp-crate"
        pkg_dir.mkdir(parents=True, exist_ok=True)
        archive = pkg_dir / f"{crate}-{ver}.crate"
        if crate in self.tarball_sizes:
            with archive.open("wb") as handle:
                handle.truncate(self.tarball_sizes[crate])
            return
        with tarfile.open(archive, mode="w:gz") as bundle:
            if crate not in self.tarball_omit_cargo_toml:
                default_toml = f'[package]\nname = "{crate}"\nversion = "{ver}"\n'.encode()
                payload = self.tarball_cargo_toml.get(crate, default_toml)
                info = tarfile.TarInfo(name=f"{crate}-{ver}/Cargo.toml")
                info.size = len(payload)
                bundle.addfile(info, io.BytesIO(payload))
            for entry_name, entry_type, data in self.tarball_extra_entries.get(crate, ()):
                extra = tarfile.TarInfo(name=entry_name)
                extra.type = entry_type
                if entry_type == tarfile.SYMTYPE:
                    extra.linkname = "/etc/passwd"
                    bundle.addfile(extra)
                elif entry_type in {tarfile.FIFOTYPE, tarfile.DIRTYPE}:
                    bundle.addfile(extra)
                else:
                    extra.size = len(data)
                    bundle.addfile(extra, io.BytesIO(data))

    def __call__(self, argv: list[str], **kwargs: object) -> subprocess.CompletedProcess:
        if argv[:2] == ["cargo", "metadata"]:
            cwd = kwargs.get("cwd")
            self.metadata_cwds.append(cwd if isinstance(cwd, Path) else None)
            return subprocess.CompletedProcess(argv, 0, json.dumps(self._materialize_metadata()), "")
        self.publishes.append(argv)
        patch_text = ""
        if "--config" in argv:
            cfg = Path(argv[argv.index("--config") + 1])
            if cfg.is_file():
                patch_text = cfg.read_text(encoding="utf-8")
                self.patch_contents.append(patch_text)
        crate = Path(argv[argv.index("--manifest-path") + 1]).parent.name
        is_dry_run = "--dry-run" in argv
        if is_dry_run and any(f'"{dep}"' not in patch_text for dep in self.fail_dry_run_without_patch):
            return subprocess.CompletedProcess(argv, 101, "", "error: registry resolution failed")
        if (crate, is_dry_run) in self.fail_on:
            code, said = self.fail_on[(crate, is_dry_run)]
            return subprocess.CompletedProcess(argv, code, "", said)
        if not is_dry_run and self.refusals:
            code, said = self.refusals.pop(0)
            return subprocess.CompletedProcess(argv, code, "", said)
        if is_dry_run:
            self._write_archive(crate)
        return subprocess.CompletedProcess(argv, 0, "", "")

    def dry_runs(self) -> list[str]:
        return [
            Path(argv[argv.index("--manifest-path") + 1]).parent.name for argv in self.publishes if "--dry-run" in argv
        ]

    def uploads(self) -> list[str]:
        return [
            Path(argv[argv.index("--manifest-path") + 1]).parent.name
            for argv in self.publishes
            if "--dry-run" not in argv
        ]


@pytest.fixture
def cargo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Cargo:
    recorded = Cargo(tmp_path / "checkout", tmp_path / "target")
    monkeypatch.setattr(subprocess, "run", recorded)
    monkeypatch.setattr(crates_io_adapter.time, "sleep", lambda _: None)
    monkeypatch.delenv("CARGO_REGISTRY_TOKEN", raising=False)
    return recorded


def test_dry_run_and_two_phase_upload_ordering(tmp_path, cargo, monkeypatch) -> None:
    artifact = Artifact("cargo", tmp_path, "shared")
    contract.check(publish_factory.new(default_registry()), PRODUCT, artifact, True)
    assert cargo.dry_runs() == ["base", "core", "language", "cli"]
    assert cargo.uploads() == []
    assert cargo.metadata_cwds == [tmp_path]
    cargo.publishes.clear()

    with pytest.raises(RuntimeError, match="no crates.io token"):
        publish_factory.new(default_registry()).publish(PRODUCT, artifact, False)
    assert cargo.publishes == []
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    publish_factory.new(default_registry()).publish(PRODUCT, artifact, False)
    assert cargo.dry_runs() == ["base", "core", "language", "cli"]
    assert cargo.uploads() == ["base", "core", "language", "cli"]
    assert [("--dry-run" in argv) for argv in cargo.publishes] == [True, True, True, True, False, False, False, False]


def test_dry_run_then_real_publish_on_same_adapter_reruns_with_pending_only_patches(
    tmp_path, cargo, monkeypatch
) -> None:
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    artifact = Artifact("cargo", tmp_path, "shared")
    job = publish_factory.new(default_registry(versions={("base", "1.0.0")}))
    cargo.fail_dry_run_without_patch.add("base")
    job.publish(PRODUCT, artifact, True)
    assert cargo.dry_runs() == ["base", "core", "language", "cli"]
    with pytest.raises(subprocess.CalledProcessError):
        job.publish(PRODUCT, artifact, False)
    assert cargo.uploads() == []


def test_yanked_build_collision_and_stale_retry_abort_with_zero_uploads(tmp_path, cargo, monkeypatch) -> None:
    """Yanked leaves, SemVer build-metadata collisions, and yanks occurring after a failed preflight all abort cleanly."""
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    artifact = Artifact("cargo", tmp_path, "shared")
    registry = default_registry(versions={("base", "1.0.0")}, yanked={("language", "1.0.0")})
    with pytest.raises(RuntimeError, match=r"already occupied.*language 1\.0\.0"):
        publish_factory.new(registry).publish(PRODUCT, artifact, False)
    assert cargo.publishes == []

    # SemVer build-metadata collision (`1.0.0+one` on crates.io blocks `1.0.0+two`).
    cargo.version_override = "1.0.0+two"
    build_reg = default_registry(versions={("language", "1.0.0+one")})
    with pytest.raises(RuntimeError, match=r"already occupied.*language 1\.0\.0\+two"):
        publish_factory.new(build_reg).publish(dataclasses.replace(PRODUCT, version="1.0.0+two"), artifact, False)
    assert cargo.publishes == []
    cargo.version_override = None

    # Failed preflight MUST NOT cache `base` as published when `base` is later yanked.
    reg2 = default_registry(versions={("base", "1.0.0")})
    job = publish_factory.new(reg2)
    cargo.fail_on[("cli", True)] = (101, "dry-run failed")
    with pytest.raises(subprocess.CalledProcessError):
        job.publish(PRODUCT, artifact, False)
    assert cargo.uploads() == []
    cargo.fail_on.clear()
    reg2.yanked.add(("base", "1.0.0"))
    with pytest.raises(RuntimeError, match=r"already occupied.*base 1\.0\.0"):
        job.publish(PRODUCT, artifact, False)
    assert cargo.uploads() == []


def test_preflight_bad_keywords_and_canonicalized_crate_abort_before_any_upload(tmp_path, cargo, monkeypatch) -> None:
    bad_cli = dict(
        package("cli", dependency("core"), dependency("language", None), dependency("serde", path=False)),
        keywords=["one", "two", "three", "four", "five", "six"],
    )
    monkeypatch.setitem(
        METADATA, "packages", [bad_cli if each["name"] == "cli" else each for each in METADATA["packages"]]
    )
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    with pytest.raises(ValueError, match="cli: declares 6 keywords"):
        publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.publishes == []

    monkeypatch.undo()
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    monkeypatch.setattr(subprocess, "run", cargo)
    monkeypatch.setattr(crates_io_adapter.time, "sleep", lambda _: None)

    @contextmanager
    def json_resp(payload: dict):
        yield io.BytesIO(json.dumps(payload).encode("utf-8"))

    def lookup(request, timeout):
        if request.full_url in {
            "https://crates.io/api/v1/crates/base",
            "https://crates.io/api/v1/crates/core",
            "https://crates.io/api/v1/crates/language",
        }:
            name = request.full_url.rsplit("/", 1)[-1]
            return json_resp({"crate": {"id": name, "name": name}, "versions": []})
        if request.full_url == "https://crates.io/api/v1/crates/cli":
            return json_resp({"crate": {"id": "cli_other", "name": "cli_other"}, "versions": []})
        raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(urllib.request, "urlopen", lookup)
    with pytest.raises(RuntimeError, match=r"Trusted Publishing cannot create brand-new crates \(cli\)"):
        publish_factory.new(registry_factory.new(ROOT)).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.publishes == []


def test_excluded_foreign_dep_and_dry_run_patches_scope(tmp_path, cargo, monkeypatch) -> None:
    base_pkg = next(each for each in METADATA["packages"] if each["name"] == "base")
    monkeypatch.setitem(
        METADATA, "workspace_members", [mid for mid in METADATA["workspace_members"] if mid != base_pkg["id"]]
    )
    assert not owned(METADATA, base_pkg)
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    for reg in (default_registry(), default_registry(yanked={("base", "1.0.0")})):
        with pytest.raises(RuntimeError, match=r"unavailable or yanked.*base 1\.0\.0"):
            publish_factory.new(reg).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
        assert cargo.publishes == []

    ready = default_registry(versions={("base", "1.0.0"), ("core", "1.0.0")})
    publish_factory.new(ready).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.uploads() == ["language", "cli"]
    assert cargo.patch_contents and all(
        '"base"' not in text and '"core"' not in text and '"language"' in text and '"cli"' in text
        for text in cargo.patch_contents
    )


def test_preflight_tarball_limits_and_packaged_manifest_abort_before_any_upload(tmp_path, cargo, monkeypatch) -> None:
    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    cargo.tarball_sizes["cli"] = MAX_CRATE_TARBALL_BYTES + 1
    with pytest.raises(RuntimeError, match="exceeds"):
        publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.uploads() == []

    cargo.tarball_sizes.clear()
    monkeypatch.setattr(_validate, "MAX_CRATE_UNPACKED_BYTES", 512)
    with pytest.raises(RuntimeError, match="decompressed tarball stream"):
        publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.uploads() == []
    monkeypatch.setattr(_validate, "MAX_CRATE_UNPACKED_BYTES", 512 * 1024 * 1024)

    for entries, pattern in (
        ([("cli-1.0.0/link", tarfile.SYMTYPE, b"")], "forbidden entry"),
        ([("cli-1.0.0/pipe", tarfile.FIFOTYPE, b"")], "forbidden entry"),
        ([("cli-1.0.0", tarfile.REGTYPE, b"bad")], "regular file cannot have root prefix"),
        ([("cli-1.0.0/./x", tarfile.REGTYPE, b"x")], "noncanonical path"),
        ([("cli-1.0.0/dir:x", tarfile.REGTYPE, b"x")], "forbidden filename characters"),
        ([("cli-1.0.0/\ufeffbom.rs", tarfile.REGTYPE, b"x")], "forbidden filename characters"),
        ([("other-1.0.0/lib.rs", tarfile.REGTYPE, b"fn a() {}")], "outside cli-1.0.0/"),
        ([("cli-1.0.0/CARGO.TOML", tarfile.REGTYPE, b"dup")], "duplicate path"),
        ([("cli-1.0.0/foo", tarfile.REGTYPE, b"x"), ("cli-1.0.0/foo/bar", tarfile.REGTYPE, b"y")], "path conflict"),
        (
            [("cli-1.0.0/.cargo_vcs_info.json", tarfile.REGTYPE, b"a" * (MAX_UPLOAD_METADATA_BYTES + 1))],
            ".cargo_vcs_info.json",
        ),
    ):
        cargo.tarball_extra_entries["cli"] = entries
        with pytest.raises(RuntimeError, match=pattern):
            publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
        assert cargo.uploads() == []
    cargo.tarball_extra_entries.clear()

    cargo.tarball_omit_cargo_toml.add("cli")
    with pytest.raises(RuntimeError, match="missing required cli-1.0.0/Cargo.toml"):
        publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    cargo.tarball_omit_cargo_toml.clear()

    for bad_toml, pattern in (
        (b"[package\nbroken", "packaged Cargo.toml is malformed"),
        (b'[package]\nname = "other"\nversion = "1.0.0"\n', "does not match"),
        (b'[package]\nname = "cli"\nversion = "1.0.0"\n[dev-dependencies]\nwild = "*"\n', "missing or wildcard"),
        (b'[package]\nname = "cli"\nversion = "1.0.0"\n[dev-dependencies]\nhelper = "x"\n', "missing or wildcard"),
        (b'[package]\nname = "cli"\nversion = "1.0.0"\n[dev-dependencies]\nhelper = "X"\n', "missing or wildcard"),
        (b'[package]\nname = "cli"\nversion = "1.0.0"\n[dependencies]\nhelper = "= *"\n', "missing or wildcard"),
        (
            f'[package]\nname = "cli"\nversion = "1.0.0"\n[dependencies]\n{"a" * 65} = {{ package = "d", version = "1" }}\n'.encode(),
            "invalid dependency key",
        ),
        (b'[package]\nname = "cli"\nversion = "1.0.0"\nreadme = "MISSING.md"\n', "missing declared readme"),
        (b"x" * (MAX_UPLOAD_METADATA_BYTES + 1), "cli-1.0.0/Cargo.toml"),
    ):
        cargo.tarball_cargo_toml["cli"] = bad_toml
        with pytest.raises(RuntimeError, match=pattern):
            publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)

    cargo.tarball_cargo_toml["cli"] = b'[package]\nname = "cli"\nversion = "1.0.0"\nreadme = "PACKAGED_README.md"\n'
    cargo.tarball_extra_entries["cli"] = [
        ("cli-1.0.0/PACKAGED_README.md", tarfile.REGTYPE, b"#" * (MAX_UPLOAD_METADATA_BYTES + 1))
    ]
    with pytest.raises(RuntimeError, match="cli-1.0.0/PACKAGED_README.md"):
        publish_factory.new(default_registry()).publish(PRODUCT, Artifact("cargo", tmp_path, "shared"), False)
    assert cargo.uploads() == []


def test_idempotency_unpublishable_and_rate_limit_retries(tmp_path, cargo, monkeypatch, capsys) -> None:
    artifact = Artifact("cargo", tmp_path, "shared")
    unpublishable = dataclasses.replace(PRODUCT, publishable=False)
    for dry_run in (True, False):
        publish_factory.new(default_registry()).publish(unpublishable, artifact, dry_run)
    assert cargo.publishes == []
    assert "not yet possible" in capsys.readouterr().out

    monkeypatch.setenv("CARGO_REGISTRY_TOKEN", "from-the-release-environment")
    job = publish_factory.new(default_registry())
    job.publish(PRODUCT, artifact, True)
    job.publish(PRODUCT, artifact, False)
    job.publish(dataclasses.replace(PRODUCT, package="language"), artifact, False)
    assert cargo.dry_runs() == ["base", "core", "language", "cli"]
    assert cargo.uploads() == ["base", "core", "language", "cli"]

    refused = (
        "error: failed to publish to registry at https://crates.io\n\nCaused by:\n  the remote server responded with an error "
        "(status 429 Too Many Requests): You have published too many new crates in a short period of time. Please try again "
        "after Fri, 30 Oct 2026 17:10:00 GMT or email help@crates.io to have your limit increased."
    )
    now = datetime(2026, 10, 30, 17, 0, 0, tzinfo=UTC)
    assert rate_limit_wait(refused, now) == 600 + 15
    assert rate_limit_wait("status 429 Too Many Requests", now) == DEFAULT_WAIT_SECONDS
    assert rate_limit_wait("error: some other failure", now) is None

    cargo.publishes.clear()
    waits: list[float] = []
    monkeypatch.setattr(adapter.time, "sleep", waits.append)
    cargo.refusals = [(101, refused)]
    publish_factory.new(default_registry()).publish(PRODUCT, artifact, False)
    assert cargo.uploads() == ["base", "base", "core", "language", "cli"]
    assert len(waits) == 1

    cargo.publishes.clear()
    cargo.refusals = [(101, "error: the manifest is invalid")]
    with pytest.raises(subprocess.CalledProcessError):
        publish_factory.new(default_registry()).publish(PRODUCT, artifact, False)
    assert cargo.uploads() == ["base"]


ENTRY_PACKAGES = {
    "tastemaker": "idiomatic-sh-tastemaker",
    "ryo": "idiomatic-sh-ryo-sdk",
    "asymptote": "idiomatic-sh-asymptote",
}


@pytest.fixture
def metadata(product: str, monkeypatch: pytest.MonkeyPatch) -> dict:
    monkeypatch.setenv("RUSTC_WRAPPER", "")
    return cargo_metadata(ROOT / "projects" / product / "Cargo.toml")


@pytest.mark.parametrize(("product", "package"), ENTRY_PACKAGES.items())
def test_each_products_real_order_puts_every_dependency_before_its_dependent(package: str, metadata: dict) -> None:
    order = publication_order(metadata, package)
    position = {each["id"]: index for index, each in enumerate(order)}
    assert any(each["name"] == package for each in order)
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    for each in order:
        for edge in nodes[each["id"]]["deps"]:
            if (
                edge["pkg"] in position
                and edge["pkg"] != each["id"]
                and any(k["kind"] != "dev" for k in edge["dep_kinds"])
            ):
                assert position[edge["pkg"]] < position[each["id"]]
        assert publishable_to_registry(each.get("publish"), "crates-io"), f"{each['name']} cannot publish to crates.io"
        assert each["description"] and each["license"] == "MIT" and each["repository"], each["name"]
        assert validate_publish_metadata(each) == [], f"{each['name']}: {validate_publish_metadata(each)}"


@pytest.mark.parametrize(("product", "package"), ENTRY_PACKAGES.items())
def test_each_products_real_order_holds_every_crate_of_this_checkout_the_entry_links(
    package: str, metadata: dict
) -> None:
    local = {each["id"]: each["name"] for each in metadata["packages"] if each["source"] is None}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = next(identity for identity, name in local.items() if name == package)
    reached, pending = set(), [root]
    while pending:
        identity = pending.pop()
        if identity in reached:
            continue
        reached.add(identity)
        pending += [
            dep["pkg"]
            for dep in nodes[identity]["deps"]
            if dep["pkg"] in local and any(kind["kind"] != "dev" for kind in dep["dep_kinds"])
        ]
    published = {each["id"] for each in publication_order(metadata, package)}
    assert reached <= published
    workspace_members = set(metadata["workspace_members"])
    publishable_members = {
        each["id"]
        for each in metadata["packages"]
        if each["id"] in workspace_members and publishable_to_registry(each.get("publish"), "crates-io")
    }
    assert publishable_members <= published
    if package == "idiomatic-sh-ryo-sdk":
        assert "idiomatic-sh-ryo-rust" in names(publication_order(metadata, package))


@pytest.mark.parametrize(("product", "package"), ENTRY_PACKAGES.items())
def test_each_product_publishes_only_its_own_crates(product: str, package: str, metadata: dict) -> None:
    order = publication_order(metadata, package)
    own = {each["name"] for each in order if owned(metadata, each)}
    prefix = f"idiomatic-sh-{product}-"
    assert own and all(name == package or name.startswith(prefix) for name in own)
    assert not [each["name"] for each in order if not owned(metadata, each) and each["name"].startswith(prefix)]
