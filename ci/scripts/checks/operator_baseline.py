"""Keep established standalone operator captures when all current replay evidence disappears."""

import argparse
import re
import subprocess
from pathlib import Path

import tomllib

if __package__:
    from .component_replays import manifests
    from .component_timings import base_revision
else:
    from component_replays import manifests
    from component_timings import base_revision

OPERATORS = Path("projects/ryo/crates/kernel/operators")
FIXTURES = OPERATORS / "tests/fixtures"


def identities(capture):
    """Match the standalone operation identifiers used by hot-operator-replays."""
    return {
        key
        for key, count in capture["operations"].items()
        if re.fullmatch("[a-z][a-z0-9_]*", key) and type(count) is int
    }


def check(root, base):
    """Compare a required Git base with the working tree, including uncommitted changes."""

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root)

    if not base:
        raise ValueError("Missing Git comparison base")
    revision = (
        git("rev-parse", "--verify", "--end-of-options", f"{base}^{{commit}}")
        .decode()
        .strip()
    )
    paths = git("ls-tree", "-r", "--name-only", "-z", revision, "--", str(FIXTURES))
    required = set()
    for raw in paths.split(b"\0"):
        name = raw.decode()
        if (
            name.endswith("/case.toml")
            and len(Path(name).relative_to(FIXTURES).parts) == 3
        ):
            capture = tomllib.loads(git("show", f"{revision}:{name}").decode())
            required.update(identities(capture))
    if not required:
        raise ValueError(f"No standalone operator baseline at {base}")
    current = set()
    for path, _, capture in manifests(root / OPERATORS):
        if len(path.relative_to(root / FIXTURES).parts) == 3:
            current.update(identities(capture))
    missing = sorted(required - current)
    if missing:
        raise ValueError(
            "Missing operator replay captures from base: " + ", ".join(missing)
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--base",
        default=base_revision(),
        help="PR base SHA, previous push SHA or local comparison ref",
    )
    args = parser.parse_args()
    try:
        check(Path(__file__).resolve().parents[3], args.base)
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"operator baseline: {error}\n")
