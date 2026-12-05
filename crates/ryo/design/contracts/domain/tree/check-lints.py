"""Compare the isolated crate's inherited lint policy and reject local suppressions."""
import re
import subprocess
import sys
import tomllib
from pathlib import Path


def main(tree):
    original = subprocess.check_output([
        "git", "-C", "/workspaces/idiomatic-public-benchmark", "show", "2a207464c:crates/ryo/Cargo.toml",
    ], text=True)
    required = tomllib.loads(original)["workspace"]["lints"]
    manifest = tree / "Cargo.toml"
    content = tomllib.loads(manifest.read_text())
    if content["workspace"]["lints"] != required or content["lints"] != {"workspace": True}:
        raise ValueError("copy the pinned workspace lint tables and inherit them")
    for path in tree.rglob("*"):
        rel = path.relative_to(tree)
        if not path.is_file() or rel.parts[0] in {"target", ".git"} or path.suffix not in {".rs", ".toml"}:
            continue
        text = path.read_text()
        if path == manifest:
            text = re.sub(r'^\[workspace\.lints\.\w+\][^\n]*\n(?:[^\[\n][^\n]*\n|\n)*', '', text, flags=re.M)
        rust = r'#\s*!?\s*\[\s*(?:allow|expect|ignore)\b|cfg_attr\s*\([^]]*\b(?:allow|expect|ignore)\b'
        suppression = r'//[/!]?\s*(?:ignore\s*:|(?:tm|tastemaker)\s*:\s*ignore)|^\s*(?:allow|expect|baseline)\s*='
        config = r'=\s*"(?:allow|expect)"|--cap-lints(?:=|\s+)allow'
        if re.search(f"{rust}|{suppression}|{config}", text, re.I | re.M):
            raise ValueError(f"local suppression in {rel}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
