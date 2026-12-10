"""Verify the locked, all-target Cargo dependency graph of every repository-global tool."""

import argparse
from collections import deque
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib
from urllib.parse import urlsplit


CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
FIRST_PARTY_GIT = {"github.com/idiomatic-sh/idiomatic"}
# Additional Git remotes and registries require explicit provenance review.
EXTERNAL_GIT = {"github.com/rust-lang/rust-clippy"}
# Published crates.io identities retired from the current product workspace. The tag retains
# the original release-plz package registration, independent of any fetched crate's own hints.
HISTORICAL_PRODUCTS = {
    "idiomatic-sh-ryo-derived": "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    "idiomatic-sh-ryo-execution-runtime": "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    "idiomatic-sh-ryo-operators": "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    "idiomatic-sh-ryo-javascript": "idiomatic-sh-tastemaker-v0.1.3:crates/ryo/release-plz.toml",
}


def git_url(source):
    """Normalize Cargo's Git transport spelling without conflating different hosts or paths."""
    value = source.removeprefix("git+")
    if value.startswith("git@") and ":" in value.split("/", 1)[0]:
        host, path = value[4:].split(":", 1)
        value = f"ssh://{host}/{path}"
    url = urlsplit(value)
    if url.scheme not in {"https", "ssh", "git"} or not url.hostname or url.port is not None:
        raise ValueError(f"unregistered Git source {source}")
    path = url.path.strip("/").removesuffix(".git")
    return url.hostname.lower() + "/" + (path.lower() if url.hostname.lower() == "github.com" else path)


def command(root, *argv):
    return subprocess.check_output(argv, cwd=root, text=True)


def metadata(root, manifest, *, members_only=False):
    args = ["cargo", "metadata", "--locked", "--offline", "--all-features",
            "--format-version", "1", "--manifest-path", str(manifest)]
    if members_only:
        args.append("--no-deps")
    return json.loads(command(root, *args))


def check_configuration(root, manifest):
    """Refuse unregistered source rewrites at any configuration scope of the tool."""
    directories = {Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))}
    for location in (manifest.parent, root):
        directories.update(parent / ".cargo" for parent in (location, *location.parents))
    for directory in directories:
        for name in ("config", "config.toml"):
            config = directory / name
            if not config.is_file():
                continue
            data = tomllib.loads(config.read_text())
            if any("replace-with" in source for source in data.get("source", {}).values()):
                raise ValueError(f"unregistered Cargo source replacement in {config}")
            if data.get("patch") or data.get("paths") or data.get("include"):
                raise ValueError(f"unregistered Cargo patch, path override or included config in {config}")
    for key in os.environ:
        if key.startswith("CARGO_SOURCE_") or key == "CARGO_PATHS":
            raise ValueError(f"unregistered Cargo dependency source override: {key}")


def published_products(root):
    """Register default-registry identities from the repository's actual product workspaces."""
    paths = set()
    for pattern in tomllib.loads((root / "asymptote.toml").read_text())["members"]:
        for product in root.glob(pattern):
            manifest = product / "Cargo.toml"
            if manifest.is_file():
                paths.add(manifest)
            joined = product / "tmp/Cargo.toml"
            if joined.is_file():
                paths.add(joined)
            tools = product / "tools"
            if tools.is_dir():
                paths.update(tools.glob("*/Cargo.toml"))
    names = dict(HISTORICAL_PRODUCTS)
    for manifest in sorted(paths):
        release = manifest.with_name("release-plz.toml")
        if release.exists():
            for entry in tomllib.loads(release.read_text()).get("package", []):
                names[entry["name"]] = str(release.relative_to(root))
        graph = metadata(root, manifest, members_only=True)
        members = set(graph["workspace_members"])
        for package in graph["packages"]:
            if package["id"] not in members or package["publish"] == []:
                continue
            registries = package["publish"]
            if registries is None or "crates-io" in registries:
                names[package["name"]] = Path(package["manifest_path"]).relative_to(root)
    return names


def tool_manifests(root):
    """Include indexed and newly added sources without accidentally discovering Cargo build outputs."""
    paths = command(root, "git", "ls-files", "-co", "--exclude-standard", "-z", "--", "tools").split("\0")
    tools = root / "tools"
    found = set()
    for name in filter(None, paths):
        path = root / name
        if path.is_symlink() and not path.resolve(strict=True).is_relative_to(tools):
            raise ValueError(f"global tool path {name} resolves outside tools: {path.resolve()}")
        if name == "tools/perf/e2e-gate/runner/Cargo.toml":
            continue
        if path.name == "Cargo.toml" and path.exists():
            found.add(path)
    if not found:
        raise ValueError("no repository-global Cargo manifests found")
    return sorted(found)


def archive_product(root, manifest, name):
    """Attribute an archived package to any product location proven by this repository's history."""
    stamp = manifest.with_name(".cargo_vcs_info.json")
    if not stamp.is_file():
        return None
    info = json.loads(stamp.read_text())
    revision = info.get("git", {}).get("sha1", "")
    if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
        return None
    path = Path(info.get("path_in_vcs", "")) / "Cargo.toml"
    if path.is_absolute() or ".." in path.parts or not (path.is_relative_to("crates") or path.is_relative_to("projects")):
        return None
    result = subprocess.run(["git", "show", f"{revision}:{path}"], cwd=root,
                            text=True, capture_output=True)
    if result.returncode == 0 and tomllib.loads(result.stdout).get("package", {}).get("name") == name:
        return f"{revision}:{path}"
    return None


def check_source(root, pkg, checksums, products, global_packages):
    name, version, source = pkg["name"], pkg["version"], pkg["source"]
    manifest = Path(pkg["manifest_path"]).resolve(strict=True)
    if source is None:
        if not manifest.is_relative_to(root / "tools"):
            raise ValueError(f"local package resolves outside tools: {manifest}")
        return str(manifest.relative_to(root))
    if source == CRATES_IO:
        origin = products.get(name) or archive_product(root, manifest, name)
        if origin:
            raise ValueError(f"crates.io product {name} ({origin})")
        checksum = checksums.get((name, version, source))
        if not checksum or len(checksum) != 64 or any(c not in "0123456789abcdef" for c in checksum):
            raise ValueError(f"no locked checksum for {name} {version} from {source}")
        # An unregistered historical package with first-party repository metadata needs review.
        # The hint may trigger a refusal but can never certify ownership.
        hint = pkg.get("repository")
        if hint and name not in global_packages:
            try:
                declared_repo = git_url(hint)
            except ValueError:
                declared_repo = None
            if declared_repo in FIRST_PARTY_GIT:
                raise ValueError(f"unregistered first-party provenance hint for {name}: {hint}")
        return f"{source} sha256={checksum}"
    if source.startswith("git+"):
        remote = git_url(source)
        revision = urlsplit(source).fragment
        if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
            raise ValueError(f"unlocked Git revision for {name}: {source}")
        if remote in FIRST_PARTY_GIT:
            checkout = Path(command(manifest.parent, "git", "rev-parse", "--show-toplevel").strip())
            package_path = manifest.relative_to(checkout)
            if not package_path.is_relative_to("tools") or global_packages.get(name) != package_path:
                raise ValueError(f"Git product or unregistered global package {name} at {remote}/{package_path}")
        elif remote not in EXTERNAL_GIT:
            raise ValueError(f"unregistered Git source {remote} for {name}")
        return f"{remote} git={revision}"
    raise ValueError(f"unregistered package source {source} for {name}")


def validate_graph(root, graph, products, global_packages=None):
    packages = {p["id"]: p for p in graph["packages"]}
    nodes = {n["id"]: n for n in graph["resolve"]["nodes"]}
    global_packages = dict(global_packages or {})
    roots = []
    for package_id in graph["workspace_members"]:
        p = packages[package_id]
        path = Path(p["manifest_path"]).resolve(strict=True)
        if path.is_relative_to(root / "tools"):
            global_packages[p["name"]] = path.relative_to(root)
            roots.append(package_id)
    if not roots:
        raise ValueError("Cargo metadata found no global tool package")
    lock = Path(graph["workspace_root"]) / "Cargo.lock"
    checksums = {(p["name"], p["version"], p.get("source")): p.get("checksum")
                 for p in tomllib.loads(lock.read_text())["package"]}
    seen = set()
    queue = deque((pkg, packages[pkg]["name"]) for pkg in sorted(roots))
    receipt = []
    while queue:
        pkg, chain = queue.popleft()
        if pkg in seen:
            continue
        seen.add(pkg)
        package = packages[pkg]
        try:
            evidence = check_source(root, package, checksums, products, global_packages)
        except ValueError as error:
            raise ValueError(f"{chain}: {error}") from error
        receipt.append(f"{package['name']} {package['version']} {evidence}")
        for edge in nodes[pkg]["deps"]:
            kinds = ", ".join(f"{kind['kind'] or 'normal'} {kind['target'] or '*'}" for kind in edge["dep_kinds"])
            queue.append((edge["pkg"], f"{chain} -> {edge['name']} [{kinds}] ({packages[edge['pkg']]['name']})"))
    return sorted(receipt)


def audit(root, fetch=False):
    products = published_products(root)
    workspaces = {}
    global_packages = {}
    for manifest in tool_manifests(root):
        check_configuration(root, manifest)
        inventory = metadata(root, manifest, members_only=True)
        workspaces.setdefault(inventory["workspace_root"], manifest)
        for p in inventory["packages"]:
            path = Path(p["manifest_path"]).resolve(strict=True)
            if path.is_relative_to(root / "tools"):
                global_packages[p["name"]] = path.relative_to(root)
    for manifest in workspaces.values():
        if fetch:
            # Acquire locked archives for a cold CI machine before the offline ownership check.
            subprocess.run(["cargo", "fetch", "--locked", "--manifest-path", str(manifest)], cwd=root, check=True)
        graph = metadata(root, manifest)
        for line in validate_graph(root, graph, products, global_packages):
            print(f"{manifest.relative_to(root)}: {line}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--fetch", action="store_true", help="populate the locked Cargo cache before the offline check")
    args = cli.parse_args()
    try:
        audit(Path(__file__).resolve().parents[3], args.fetch)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
