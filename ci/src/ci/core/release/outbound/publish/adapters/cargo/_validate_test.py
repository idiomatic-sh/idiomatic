"""Behavioral proofs for crates.io manifest, SPDX, URL/IDNA, wildcard-semver, and badge validation."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

import pytest
from ci.core.release.outbound.publish.adapters.cargo._validate import (
    estimate_upload_metadata_bytes,
    is_stripped_dev_dep,
    is_valid_http_url,
    is_valid_spdx_expression,
    is_wildcard_version_req,
    manifest_badges,
    tarball_path,
    validate_publish_metadata,
    verify_tarball,
)

ROOT = Path(__file__).resolve().parents[9]


def _dep(
    name: str,
    kind: str | None = None,
    req: str = "^1.0.0",
    path: bool | str = True,
    source: str | None = None,
    rename: str | None = None,
) -> dict:
    entry: dict[str, object] = {
        "name": name,
        "kind": kind,
        "req": req,
        "optional": False,
        "path": path if isinstance(path, str) else (f"/checkout/{name}" if path else None),
    }
    if source is not None:
        entry["source"] = source
    if rename is not None:
        entry["rename"] = rename
    return entry


def _pkg(
    tmp_path: Path,
    name: str = "demo",
    *dependencies: dict,
    manifest_path: str | None = None,
    write_manifest: bool = True,
    version: str = "1.0.0",
    keywords: list[str] | None = None,
    categories: list[str] | None = None,
    features: dict[str, list[str]] | None = None,
    badges: dict[str, object] | None = None,
    links: str | None = None,
    description: str | None = "Demo crate.",
    license: str | None = "MIT",
    license_file: str | None = None,
    repository: str | None = "https://github.com/idiomatic-sh/idiomatic",
    homepage: str | None = None,
    documentation: str | None = None,
    readme: str | None = None,
) -> dict:
    manifest = Path(manifest_path) if manifest_path is not None else tmp_path / "Cargo.toml"
    if write_manifest and not manifest.is_file():
        manifest.write_text(f'[package]\nname = "{name}"\nversion = "{version}"\n', encoding="utf-8")
    return {
        "id": f"path+file://{manifest.parent}#{name}@{version}",
        "name": name,
        "version": version,
        "source": None,
        "publish": None,
        "manifest_path": str(manifest),
        "dependencies": list(dependencies),
        "features": {} if features is None else features,
        "badges": {} if badges is None else badges,
        "links": links,
        "keywords": [] if keywords is None else keywords,
        "categories": [] if categories is None else categories,
        "description": description,
        "license": license,
        "license_file": license_file,
        "repository": repository,
        "homepage": homepage,
        "documentation": documentation,
        "readme": readme,
    }


def test_wildcard_version_requirements_and_stripped_dev_deps(tmp_path: Path) -> None:
    for bad_req in ("", " ", "*", "x", "X", "= *", "^x", "~X", "*.*", ">= 1.0, *", "^1.0, x", "1.0, "):
        assert is_wildcard_version_req(bad_req), bad_req
    for good_req in ("1.*", "1.x", "1.2.X", "^1.2.3", "=1.0.0", ">=1.0, <2.0", "^1.2.3-rc.x"):
        assert not is_wildcard_version_req(good_req), good_req

    # Unversioned path and git dev-deps are stripped by Cargo during packaging.
    assert is_stripped_dev_dep(_dep("local_dev", kind="dev", req="*", path="/checkout/local_dev"))
    assert is_stripped_dev_dep(
        _dep("git_dev", kind="dev", req="*", path=False, source="git+https://example.com/repo.git")
    )
    # Registry wildcard dev-deps and versioned dev-deps are NOT stripped.
    assert not is_stripped_dev_dep(_dep("reg_wild", kind="dev", req="*", path=False))
    assert not is_stripped_dev_dep(_dep("reg_x", kind="dev", req="x", path=False))
    assert not is_stripped_dev_dep(_dep("reg_ver", kind="dev", req="^1.0", path="/checkout/reg_ver"))

    # Unversioned git dev-dep passes preflight; registry `x` / `X` / `*` dev-deps are rejected.
    git_only = _pkg(
        tmp_path,
        "git-ok",
        _dep("git_dev", kind="dev", req="*", path=False, source="git+https://example.com/repo.git"),
    )
    assert validate_publish_metadata(git_only) == []
    bad_devs = _pkg(
        tmp_path,
        "wild-devs",
        _dep("w_star", kind="dev", req="*", path=False),
        _dep("w_x", kind="dev", req="x", path=False),
        _dep("w_upper_x", kind="dev", req="X", path=False),
    )
    joined = "\n".join(validate_publish_metadata(bad_devs))
    for name in ("w_star", "w_x", "w_upper_x"):
        assert f"dependency '{name}' uses forbidden wildcard version requirement" in joined


def test_http_url_and_idna_validation() -> None:
    label_63 = "a" * 63
    for good in (
        "https://github.com/idiomatic-sh/idiomatic",
        "https://example.com/repo",
        "https://a.1-2",
        "http://127.0.0.1:8080/demo",
        "https://[2001:db8::1]:443/home",
        "https://[::ffff:192.0.2.1]/ok",
        f"https://{label_63}.{label_63}.{label_63}.{'a' * 61}",  # 253 chars exact
        f"https://{label_63}.{label_63}.{label_63}.{'a' * 61}.",  # 253 chars + trailing dot
    ):
        assert is_valid_http_url(good), good

    for bad in (
        "HTTPS://example.com/repo",
        "https://999.999.999.999/repo",
        "https://127.0.0.1./repo",
        "https://example.0xff/repo",
        "https://example.0x/",
        "https://0x7f.1/repo",
        "https://[abc]/",
        "https://[1:2:3]/",
        "https://[fe80::1%25eth0]/",
        "https://example.com:65536/home",
        "https://example.com:080/home",
        "https://example.com:/home",
        "https://user@example.com/repo",
        "https://example.com../repo",
        "https://\u212a.example",
        f"https://a.1{'a' * 63}",  # 64-char label
        f"https://{label_63}.{label_63}.{label_63}.{label_63}",  # 255 chars > 253
        f"https://{label_63}.{label_63}.{label_63}.{'a' * 62}.",  # 254 chars + trailing dot
        "http://a.b.c.xn--pokxncvks",
        "http://xn--lsa.example",
        "https://foo。999/",
        "https://xn--bcher-kva.example/repo",
        "http://xn--/",
        "http://xn--a/",
    ):
        assert not is_valid_http_url(bad), bad


def test_spdx_expression_parity_including_lowercase_operators() -> None:
    for valid in (
        "MIT",
        "MIT/Apache-2.0",
        "MIT or Apache-2.0",
        "MIT and Apache-2.0",
        "MIT or(Apache-2.0)",
        "(MIT)and Apache-2.0",
        "(MIT)or(Apache-2.0)",
        "Apache-2.0 with LLVM-exception",
        "Apache-2.0 WITH LLVM-exception",
        "(((((((((AFL-2.1))))))))) and ( AGPL-1.0-only or Apache-2.0 with LLVM-exception OR ZPL-2.0 )",
        "LicenseRef-Custom-1.0",
    ):
        assert is_valid_spdx_expression(valid), valid

    for invalid in (
        " ",
        "GPL-2.0++",
        "GPL-3.0++",
        "GPL-3.0-only+",
        "GPL-3.0-or-later+",
        "MIT WITH Rust-exception",
        "MIT Or Apache-2.0",
        "MIT And Apache-2.0",
        "Apache-2.0 With LLVM-exception",
        "MITorApache-2.0",
        "MITor(Apache-2.0)",
        "(MIT)andApache-2.0",
        "MIT WITH(LLVM-exception)",
        "MIT(Apache-2.0)",
        "L",
        "MIT OR L",
        "MIT or",
        "and MIT",
    ):
        assert not is_valid_spdx_expression(invalid), invalid


def test_missing_manifest_fails_loudly_and_real_badges_are_counted(tmp_path: Path) -> None:
    missing_pkg = _pkg(tmp_path, "ghost", manifest_path=str(tmp_path / "missing" / "Cargo.toml"), write_manifest=False)
    with pytest.raises(RuntimeError, match="manifest missing"):
        manifest_badges(missing_pkg)
    with pytest.raises(RuntimeError, match="manifest missing"):
        validate_publish_metadata(missing_pkg)

    plain_manifest = tmp_path / "plain.toml"
    plain_manifest.write_text('[package]\nname = "tiny"\nversion = "1.0.0"\n', encoding="utf-8")
    badge_manifest = tmp_path / "badges.toml"
    badge_manifest.write_text(
        '[package]\nname = "tiny"\nversion = "1.0.0"\n[badges.maintenance]\nstatus = "actively-developed"\n',
        encoding="utf-8",
    )
    no_badge = _pkg(tmp_path, "tiny", _dep("dep_a"), manifest_path=str(plain_manifest))
    with_badge = _pkg(tmp_path, "tiny", _dep("dep_a"), manifest_path=str(badge_manifest))
    assert manifest_badges(no_badge) == {}
    assert estimate_upload_metadata_bytes(with_badge, None) > estimate_upload_metadata_bytes(no_badge, None)
    expected_json = (
        '{"name":"tiny","vers":"1.0.0","deps":[{"name":"dep_a","version_req":"^1.0.0","features":[],'
        '"optional":false,"default_features":true,"target":null,"kind":"normal"}],"features":{},"authors":[],'
        '"readme":null,"readme_file":null,"keywords":[],"categories":[],"badges":{},"description":"Demo crate.",'
        '"documentation":null,"homepage":null,"license":"MIT","license_file":null,'
        '"repository":"https://github.com/idiomatic-sh/idiomatic","links":null,"rust_version":null}'
    )
    assert estimate_upload_metadata_bytes(no_badge, None) == len(expected_json.encode("utf-8"))


def test_validate_publish_metadata_checks_all_crates_io_limits(tmp_path: Path) -> None:
    (tmp_path / "LICENSE").write_text("MIT\n", encoding="utf-8")
    (tmp_path / "NUL.md").write_bytes(b"hello\x00world")
    broken = _pkg(
        tmp_path,
        "broken",
        _dep("wild", req="*"),
        _dep("wild_x", req="x"),
        _dep("bad_alias", req="^1.0", rename="a" * 65),
        version="1." + "0" * 150,
        keywords=["ok", "-lead", "twenty-one-chars-long", "has space", "valid\n", "sixth"],
        categories=["parsing", "compilers", "algorithms", "wasm", "gui", "bar"],
        features={"all": [f"v{i}" for i in range(301)], **{f"f{i}": [] for i in range(301)}},
        links="bad\x00link",
        description="bad\x00desc",
        license=" ",
        license_file="LICENSE",
        repository="http://a.b.c.xn--pokxncvks",
        homepage=" ",
        documentation="",
        readme="NUL.md",
    )
    joined = "\n".join(validate_publish_metadata(broken))
    for expected in (
        "150-character limit",
        "declares 6 keywords",
        "invalid crates.io keyword '-lead'",
        "invalid crates.io keyword 'twenty-one-chars-long'",
        "invalid crates.io keyword 'has space'",
        "invalid crates.io keyword 'valid\\n'",
        "declares 6 categories",
        "unknown crates.io category slug 'bar'",
        "declares 302 features",
        "feature 'all' enables 301 entries",
        "dependency 'wild' uses forbidden wildcard version requirement '*'",
        "dependency 'wild_x' uses forbidden wildcard version requirement 'x'",
        "dependency 'bad_alias' has invalid alias",
        "description contains a forbidden NUL byte",
        "links contains a forbidden control or NUL byte",
        "invalid SPDX license expression ' '",
        "invalid repository URL 'http://a.b.c.xn--pokxncvks'",
        "invalid homepage URL ' '",
        "invalid documentation URL ''",
        "readme 'NUL.md' contains a forbidden NUL byte",
    ):
        assert expected in joined

    # Raw CRLF JSON escaping vs multi-byte UTF-8 near 1 MiB.
    (tmp_path / "CRLF.md").write_bytes(b"a\r\n" * 240_000)
    assert any(
        "serialized crates.io upload metadata" in i
        for i in validate_publish_metadata(_pkg(tmp_path, "crlf", readme="CRLF.md"))
    )
    (tmp_path / "UTF8.md").write_bytes("é".encode() * 400_000)
    assert validate_publish_metadata(_pkg(tmp_path, "utf8", readme="UTF8.md")) == []

    # Exact 1000 vs 1001 UTF-8 byte description boundary and 64-char alias boundary.
    assert (
        validate_publish_metadata(
            _pkg(tmp_path, "exact-1000", _dep("ok_alias", rename="a" * 64), description="é" * 500)
        )
        == []
    )
    assert any(
        "1001 UTF-8 bytes" in i
        for i in validate_publish_metadata(_pkg(tmp_path, "over-1001", description=("é" * 500) + "a"))
    )


def test_verify_tarball_reads_real_cargo_publish_dry_run_archive(tmp_path: Path) -> None:
    """Real `cargo publish --dry-run` places the `.crate` archive where `tarball_path()` expects it."""
    reg = tmp_path / "reg"
    reg.mkdir()
    (reg / "config.json").write_text('{"dl":"https://example.invalid/dl","api":"https://example.invalid/api"}\n')
    for git_argv in (
        ["git", "init", "-q"],
        ["git", "add", "config.json"],
        ["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid", "commit", "-qm", "init"],
    ):
        subprocess.run(git_argv, cwd=reg, check=True, capture_output=True, text=True)

    crate_dir = tmp_path / "crate"
    (crate_dir / "src").mkdir(parents=True)
    (crate_dir / "Cargo.toml").write_text(
        '[package]\nname = "tiny-demo"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    (crate_dir / "src" / "lib.rs").write_text("pub fn ok() {}\n", encoding="utf-8")

    target_dir = tmp_path / "target"
    env = {
        **os.environ,
        "CARGO_TARGET_DIR": str(target_dir),
        "CARGO_REGISTRIES_LOCAL_INDEX": reg.as_uri(),
        "RUSTC_WRAPPER": "",
    }
    subprocess.run(
        [
            "cargo",
            "publish",
            "--dry-run",
            "--no-verify",
            "--allow-dirty",
            "--registry",
            "local",
            "--manifest-path",
            str(crate_dir / "Cargo.toml"),
        ],
        cwd=ROOT,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )

    metadata = {"target_directory": str(target_dir)}
    pkg = {"name": "tiny-demo", "version": "0.1.0"}
    archive = tarball_path(metadata, pkg)
    assert archive.is_file()
    assert verify_tarball(metadata, pkg) > 0

    archive.unlink()
    with pytest.raises(RuntimeError, match="packaged tarball missing"):
        verify_tarball(metadata, pkg)
