"""Overlay only the shared benchmark driver on the old package for an A/B run."""

import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

if len(sys.argv) != 2:
    raise SystemExit("usage: reference_driver.py CLEAN_DETACHED_REFERENCE_WORKTREE")
reference = Path(sys.argv[1]).resolve()
revision = "3f2ad67894218319cd068d90a570316ebc9529f8"


def git(*args):
    return subprocess.check_output(
        ["git", "-C", str(reference), *args], text=True
    ).strip()


if (
    git("rev-parse", "HEAD") != revision
    or git("status", "--porcelain")
    or git("branch", "--show-current")
):
    raise SystemExit("the reference must be a clean detached worktree at " + revision)
new = Path(__file__).resolve().parents[4]
old = reference / "crates/ryo"
pkg = Path("crates/domain/idiomatic-sh-ryo-table")
# The reference uses the candidate's real Cargo graph, collector and verification code.
# The table implementation under comparison stays exactly as recorded by Git.
joined = Path("joined")
(old / joined).mkdir(exist_ok=True)
for name in ("Cargo.toml", "Cargo.lock"):
    shutil.copy2(new / joined / name, old / joined / name)
shutil.copytree(new.parents[1] / "tools/instrumentation", reference / "tools/instrumentation",
                ignore=shutil.ignore_patterns("target"), dirs_exist_ok=True)
members = tomllib.loads((new / joined / "Cargo.toml").read_text())["workspace"]["members"]
for member in members:
    current = (new / joined / member).resolve()
    previous = old / current.relative_to(new)
    if current == new / pkg:
        shutil.copy2(current / "Cargo.toml", previous / "Cargo.toml")
        for dev in ("benches", "tests"):
            shutil.copytree(current / dev, previous / dev, dirs_exist_ok=True)
    else:
        shutil.copytree(current, previous, ignore=shutil.ignore_patterns("target"), dirs_exist_ok=True)

# Only the baseline has three-argument builds. Adapt the two benchmark calls to that API.
p = old / pkg / "benches/suites/row_lookup.rs"
s = p.read_text()
binding = "use ryo_table::row_lookup::service as index;"
if s.count(binding) != 1:
    raise SystemExit("cannot locate the row_lookup workload binding")
s = s.replace(binding, "use self::baseline as index;")
s += """
mod baseline {
    pub(super) use ryo_table::row_lookup::service::{get, give_back, key_of, take_keys};
    use instrumentation::{Instruments, MeasurementCount};
    use instrumentation::count_literal;
    use ryo_table::{ColumnIndex, IndexKey, IndexSpare, RowCount, RowNumber, row_lookup::service};

    pub(super) fn build<I: Instruments>(
        rows: RowCount,
        key: impl Fn(RowNumber) -> IndexKey,
        spare: &mut IndexSpare,
        _: &I,
    ) -> ColumnIndex {
        service::build(rows, key, spare)
    }

    pub(super) fn from_keys<I: Instruments>(
        rows: RowCount,
        keys: Vec<IndexKey>,
        spare: &mut IndexSpare,
        kit: &I,
    ) -> ColumnIndex {
        let start = kit.enter(instrumentation::point_literal(b"table.row_lookup.build"));
        let count = u64::try_from(usize::from(rows)).expect("reference row count");
        let index = service::from_keys(rows, keys, spare);
        kit.leave(start, &[
            MeasurementCount { name: count_literal(b"rows_in"), value: count.into() },
            MeasurementCount { name: count_literal(b"rows_out"), value: count.into() },
        ]);
        index
    }
}
"""
p.write_text(s)
source = (old / pkg / "src").relative_to(reference)
tracked = set(git("ls-tree", "-r", "--name-only", revision, "--", str(source)).splitlines())
materialized = {str(p.relative_to(reference)) for p in (reference / source).rglob("*") if p.is_file()}
if materialized != tracked:
    raise SystemExit(f"reference source inventory changed: {sorted(materialized ^ tracked)}")
for name in sorted(tracked):
    original = subprocess.check_output(["git", "-C", str(reference), "show", f"{revision}:{name}"])
    if (reference / name).read_bytes() != original:
        raise SystemExit(f"reference source bytes changed: {name}")
print(f"Verified {len(tracked)} frozen table source files, Git tree {git('rev-parse', f'{revision}:{source}')}")
