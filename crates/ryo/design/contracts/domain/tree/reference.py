"""Print the two pinned allocation ceilings from an isolated copy of the build-139 writer."""
from pathlib import Path
import shutil
import subprocess
import tempfile

GIT = ["git", "-C", "/workspaces/idiomatic-public-benchmark"]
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
            *GIT, "ls-tree", "-r", "--name-only", REV, "--",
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
        (root / "Cargo.toml").write_text("\n".join(manifest) + "\n")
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
