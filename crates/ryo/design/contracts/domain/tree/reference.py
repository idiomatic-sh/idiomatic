"""Print the two pinned allocation ceilings from an isolated copy of the build-139 writer."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

GIT = ["git", "-C", str(Path(__file__).resolve().parent)]
REV = "2a207464c"
ROOT = "crates/ryo/"


def source(path):
    return subprocess.check_output([*GIT, "show", f"{REV}:{ROOT}{path}"])


def main():
    with tempfile.TemporaryDirectory(prefix="tree-reference-") as directory:
        root = Path(directory)
        (root / "rust-toolchain.toml").write_bytes(subprocess.check_output([
            *GIT, "show", f"{REV}:rust-toolchain.toml",
        ]))
        names = subprocess.check_output([
            *GIT, "ls-tree", "--full-tree", "-r", "--name-only", REV, "--",
            ROOT + "crates/language", ROOT + "crates/relations",
        ], text=True)
        for name in names.splitlines():
            path = name.removeprefix(ROOT)
            target = root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(source(path))
        manifest = source("Cargo.toml").decode().splitlines()
        members = next(i for i, line in enumerate(manifest) if line.startswith("members = "))
        manifest[members] = 'members = ["crates/language", "crates/relations", "control"]'
        needed = {"dhat"}
        for member in (root / "crates").glob("*/Cargo.toml"):
            data = tomllib.loads(member.read_text())
            for group in ("dependencies", "build-dependencies", "dev-dependencies"):
                needed.update(key for key, dependency in data.get(group, {}).items()
                              if isinstance(dependency, dict) and dependency.get("workspace"))
        in_dependencies = False
        kept = []
        for line in manifest:
            if line.startswith("["):
                in_dependencies = line == "[workspace.dependencies]"
            if in_dependencies and "=" in line and not line.startswith("#") and line.split("=", 1)[0].strip() not in needed:
                continue
            kept.append(line)
        (root / "Cargo.toml").write_text("\n".join(kept) + "\n")
        (root / "Cargo.lock").write_bytes(source("Cargo.lock"))
        control = root / "control"
        (control / "src").mkdir(parents=True)
        shutil.copyfile(Path(__file__).with_name("reference.rs"), control / "src/main.rs")
        (control / "Cargo.toml").write_text(
            '[package]\nname="tree-reference"\nversion="0.0.0"\nedition.workspace=true\n'
            '[dependencies]\ndhat.workspace=true\n'
            'ryo_language={package="idiomatic-sh-ryo-language",path="../crates/language"}\n'
            'ryo_relations={package="idiomatic-sh-ryo-relations",path="../crates/relations"}\n'
        )
        subprocess.run(["cargo", "run", "--offline", "-p", "tree-reference"], cwd=root, check=True)


if __name__ == "__main__":
    main()
