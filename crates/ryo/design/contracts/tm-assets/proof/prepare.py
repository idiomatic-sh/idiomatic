"""Assemble a fresh offline Tastemaker workspace from the two pinned Git trees and the contract listings."""
import argparse
import os
import re
from pathlib import Path
import shutil
import subprocess
import tomllib

ASSETS = Path(__file__).resolve().parents[1]
PRODUCT = "/workspaces/idiomatic-public-benchmark"
BUILD = "2a207464c"


def copy_tree(revision, source, target):
    data = subprocess.check_output(["git", "-C", PRODUCT, "show", f"{revision}:{source}"])
    if data.startswith(f"tree {revision}:{source}\n\n".encode()):
        for child in data.decode().splitlines()[2:]:
            name = child.rstrip("/")
            copy_tree(revision, f"{source}/{name}", target / name)
    else:
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)


def prepare(work):
    work.mkdir(parents=True, exist_ok=False)
    shutil.copytree("/workspaces/idiomatic-target/ryo-tm-drafts/ryo/.git", work / ".git")
    for tree in ("tastemaker", "crates/ryo/tastemaker", "crates/tastemaker/cli/tests/fixtures/replay/roles"):
        copy_tree(BUILD, tree, work / tree)
    for name, version in {
        "distribution-wiring": "0.2.0", "distribution-tools": "0.2.0",
        "target-paths-inside": "0.1.0", "executable-written-in-process": "0.1.0",
        "no-path-attribute": "0.1.0",
    }.items():
        source = f"tastemaker/rules/{name}/{version}"
        copy_tree("f4ae3bd802", source, work / source)
    for tree in ("tastemaker", "crates/ryo/tastemaker"):
        shutil.copytree(ASSETS / tree, work / tree, dirs_exist_ok=True)
    # The two old draft paths collide with immutable releases on main.
    for release in ("idiomatic-project/0.3.6", "idiomatic-rust/0.1.17"):
        path = "tastemaker/specs/" + release
        copy_tree("f4ae3bd802", path, work / path)
    for manifest in ("tastemaker.toml", "crates/ryo/tastemaker.toml"):
        shutil.copyfile(ASSETS / manifest, work / manifest)
    stubs = work / "stubs"
    subprocess.run(["python3", ASSETS.parent / "checks/stub-workspace.py", ASSETS.parent, stubs],
                   env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}, check=True)
    manifest = tomllib.loads((ASSETS / "crates/ryo/tastemaker.toml").read_text())
    places = {row["params"]["package"]: row["include"][0] for row in manifest["specs"]
              if row["spec"].split("@")[0] == "idiomatic.arch/crate"}
    provider = next(row["include"][0] for row in manifest["specs"] if row["spec"] == "idiomatic.ryo/language")
    languages = next(row["params"]["languages"] for row in manifest["rules"]
                     if row["rule"] == "idiomatic.arch/no-language-names")
    for language in languages:
        target = Path(provider.replace("{lang}", language))
        places[target.name] = str(target)
    product = work / "crates/ryo"
    for cargo in stubs.rglob("Cargo.toml"):
        package = tomllib.loads(cargo.read_text()).get("package", {}).get("name")
        if package in places:
            destination = product / places[package]
            shutil.copytree(cargo.parent, destination, dirs_exist_ok=True)
            def relocate(match):
                name = match[1]
                if name not in places:
                    return match[0]
                relative = os.path.relpath(product / places[name], destination)
                return f'path = "{relative}"'
            (destination / "Cargo.toml").write_text(
                re.sub(r'path = "\.\./([^"]+)"', relocate, cargo.read_text()))
    root = (stubs / "Cargo.toml").read_text()
    start, end = root.index("members = ["), root.index("]", root.index("members = ["))
    members = ",\n".join(f'    "{path}"' for path in sorted(places.values(), key=lambda name: (name.startswith("crates/languages/"), name))
                          if (product / path / "Cargo.toml").is_file())
    (product / "Cargo.toml").write_text(root[:start] + f"members = [\n{members}\n" + root[end:])



if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workspace", type=Path)
    prepare(parser.parse_args().workspace)
