"""Cargo ownership checks exercise authentic metadata as well as unavailable source identities."""

from pathlib import Path
import subprocess

import pytest

from ci.scripts.checks import global_tool_dependencies as audit


def package(path, name, dependencies=""):
    path.mkdir(parents=True)
    manifest = path / "Cargo.toml"
    manifest.write_text(f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2024"\n[workspace]\n{dependencies}')
    (path / "src").mkdir()
    (path / "src/lib.rs").write_text("")
    return manifest


def graph(root, manifest):
    subprocess.run(["cargo", "generate-lockfile", "--offline", "--manifest-path", manifest],
                   cwd=root, check=True, capture_output=True)
    return audit.metadata(root, manifest)


def test_global_and_product_directions(tmp_path):
    helper = package(tmp_path / "tools/helper", "helper")
    tool = package(tmp_path / "tools/tool", "tool", '[dev-dependencies]\nhelper={path="../helper"}')
    product = package(tmp_path / "crates/product", "product", '[dependencies]\nhelper={path="../../tools/helper"}')
    checked = audit.validate_graph(tmp_path, graph(tmp_path, tool), {})
    assert ["helper 0.1.0 tools/helper/Cargo.toml", "tool 0.1.0 tools/tool/Cargo.toml"] == checked
    # A product can use the global package independently.
    assert any(pkg["name"] == "helper" for pkg in graph(tmp_path, product)["packages"])
    assert helper.exists()


@pytest.mark.parametrize(("header", "params"), [
    ("dependencies", ',optional=true'),
    ("dev-dependencies", ""),
    ('target.\'cfg(target_os = "none")\'.build-dependencies', ""),
])
def test_declared_product_dependency(tmp_path, header, params):
    package(tmp_path / "crates/product/tools/fixture", "actual-product")
    tool = package(tmp_path / "tools/tool", "tool",
                   f'[{header}]\nalias={{package="actual-product",path="../../crates/product/tools/fixture"{params}}}')
    with pytest.raises(ValueError, match=r"alias .*actual-product.*outside tools"):
        audit.validate_graph(tmp_path, graph(tmp_path, tool), {})


def test_resolved_transitive_product(tmp_path):
    package(tmp_path / "crates/product", "product")
    package(tmp_path / "tools/helper", "helper", '[dependencies]\np={package="product",path="../../crates/product"}')
    tool = package(tmp_path / "tools/tool", "tool", '[build-dependencies]\nhelper={path="../helper"}')
    with pytest.raises(ValueError, match=r"tool -> helper .* -> p .*product.*outside tools"):
        audit.validate_graph(tmp_path, graph(tmp_path, tool), {})


def test_canonical_path_through_symlink(tmp_path):
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    package(tmp_path / "crates/product", "product")
    tool = package(tmp_path / "tools/tool", "tool", '[dependencies]\np={package="product",path="../bridge"}')
    (tmp_path / "tools/bridge").symlink_to("../crates/product", target_is_directory=True)
    with pytest.raises(ValueError, match="resolves outside tools"):
        audit.tool_manifests(tmp_path)
    with pytest.raises(ValueError, match="outside tools"):
        audit.validate_graph(tmp_path, graph(tmp_path, tool), {})


def test_fetched_ownership_uses_registry_and_exact_identity(tmp_path):
    manifest = package(tmp_path / "cache/product", "product")
    pkg = dict(name="product", version="0.1.0", source=audit.CRATES_IO, manifest_path=str(manifest))
    locked = {("product", "0.1.0", audit.CRATES_IO): "1" * 64}
    with pytest.raises(ValueError, match="crates.io product"):
        audit.check_source(tmp_path, pkg, locked, {"product": "crates/x"}, {})
    # An unrelated package merely sharing a prefix is valid with its own locked checksum.
    assert "sha256=" in audit.check_source(tmp_path, pkg, locked, {"product-other": "crates/x"}, {})
    with pytest.raises(ValueError, match="unregistered package source"):
        audit.check_source(tmp_path, dict(pkg, source="registry+https://unknown.registry"), locked, {}, {})
    with pytest.raises(ValueError, match="no locked checksum"):
        audit.check_source(tmp_path, pkg, {}, {}, {})
    with pytest.raises(ValueError, match="provenance hint"):
        audit.check_source(tmp_path, dict(pkg, repository="https://github.com/idiomatic-sh/idiomatic"), locked, {}, {})


def test_git_repo_and_checkout_path_determine_product_identity(tmp_path):
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    manifest = package(tmp_path / "crates/project/fixture", "unfamiliar-name")
    source = "git+ssh://git@github.com/idiomatic-sh/idiomatic.git?rev=tag#" + "a" * 40
    pkg = dict(name="unfamiliar-name", version="0.1.0", source=source, manifest_path=str(manifest))
    with pytest.raises(ValueError, match="unregistered global package unfamiliar-name"):
        audit.check_source(tmp_path, pkg, {}, {}, {})
    with pytest.raises(ValueError, match="unregistered Git source"):
        audit.check_source(tmp_path, dict(pkg, source=source.replace("idiomatic-sh", "mirror")), {}, {}, {})


def test_source_replacement_requires_registered_identity(tmp_path, monkeypatch):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "cargo-home"))
    tool = package(tmp_path / "tools/tool", "tool")
    config = tool.parent / ".cargo/config.toml"
    config.parent.mkdir()
    config.write_text('[source.crates-io]\nreplace-with="vendor"\n[source.vendor]\ndirectory="vendor"\n')
    with pytest.raises(ValueError, match="unregistered Cargo source replacement"):
        audit.check_configuration(tmp_path, tool)


def test_published_map_tracks_nested_joined_and_product_tool_workspaces(tmp_path):
    (tmp_path / "asymptote.toml").write_text('members=["crates/*"]')
    product = tmp_path / "crates/first"
    package(product, "shipped")
    package(product / "joined", "joined-package")
    package(product / "tools/checker", "project-checker")
    for manifest in sorted(product.rglob("Cargo.toml")):
        graph(tmp_path, manifest)
    owned = audit.published_products(tmp_path)
    assert {"shipped", "joined-package", "project-checker"} <= owned.keys()
    assert "idiomatic-sh-ryo-derived" in owned


def test_historical_product_is_identified_without_its_repository_hint(tmp_path):
    import json
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    manifest = package(tmp_path / "crates/retired/custom/fixture", "unusual-history")
    subprocess.run(["git", "-C", tmp_path, "add", "."], check=True)
    subprocess.run(["git", "-C", tmp_path, "-c", "user.name=test", "-c", "user.email=test@example.com",
                    "commit", "-qm", "record exact product source"], check=True)
    revision = audit.command(tmp_path, "git", "rev-parse", "HEAD").strip()
    archive = package(tmp_path / "registry/unusual-history-0.1.0", "unusual-history")
    archive.with_name(".cargo_vcs_info.json").write_text(json.dumps({
        "git": {"sha1": revision}, "path_in_vcs": str(manifest.parent.relative_to(tmp_path))
    }))
    pkg = dict(name="unusual-history", version="0.1.0", source=audit.CRATES_IO, manifest_path=str(archive))
    with pytest.raises(ValueError, match="crates.io product unusual-history"):
        audit.check_source(tmp_path, pkg, {}, {}, {})

@pytest.mark.parametrize("setting", [
    '[patch.crates-io]\nserde={path="../product"}',
    'paths=["../product"]',
    'include=["other.toml"]',
])
def test_overrides_inside_tool_or_cargo_home(tmp_path, monkeypatch, setting):
    cargo_home = tmp_path / "cargo-home"
    cargo_home.mkdir()
    monkeypatch.setenv("CARGO_HOME", str(cargo_home))
    tool = package(tmp_path / "tools/tool", "tool")
    for location in (tool.parent / ".cargo", cargo_home):
        location.mkdir(exist_ok=True)
        config = location / "config.toml"
        config.write_text(setting)
        with pytest.raises(ValueError, match=str(config)):
            audit.check_configuration(tmp_path, tool)
        config.unlink()
    monkeypatch.setenv("CARGO_SOURCE_CRATES_IO_REPLACE_WITH", "elsewhere")
    with pytest.raises(ValueError, match="CARGO_SOURCE_CRATES_IO_REPLACE_WITH"):
        audit.check_configuration(tmp_path, tool)


def test_complete_offline_audit_and_fetch_on_workspace_members(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "cargo-home"))
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    (tmp_path / "asymptote.toml").write_text('members=["crates/*"]')
    tool = package(tmp_path / "tools/tool", "tool", '[dependencies]\nhelper={path="helper"}')
    helper = package(tool.parent / "helper", "helper")
    helper.write_text(helper.read_text().replace("[workspace]", ""))
    tool.write_text(tool.read_text().replace("[workspace]", '[workspace]\nmembers=["helper"]'))
    graph(tmp_path, tool)
    audit.audit(tmp_path, fetch=True)
    assert capsys.readouterr().out.count("0.1.0 tools/") == 2


def test_git_dependency_can_use_another_registered_global_package(tmp_path):
    subprocess.run(["git", "init", "-q", str(tmp_path)], check=True)
    manifest = package(tmp_path / "tools/other", "other")
    source = "git+https://github.com/idiomatic-sh/idiomatic.git#" + "a" * 40
    pkg = dict(name="other", version="0.1.0", source=source, manifest_path=str(manifest))
    registered = {"other": Path("tools/other/Cargo.toml")}
    assert "git=" in audit.check_source(tmp_path, pkg, {}, {}, registered)
    external = dict(pkg, source=source.replace("idiomatic-sh/idiomatic", "rust-lang/rust-clippy"))
    assert "rust-lang/rust-clippy" in audit.check_source(tmp_path, external, {}, {}, {})
