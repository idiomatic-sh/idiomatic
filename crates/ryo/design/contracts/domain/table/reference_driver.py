"""Overlay only the shared benchmark driver on the old package for an A/B run."""

import re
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
new_pkg = Path("crates/kernel/table/interface")
old_pkg = Path("crates/domain/idiomatic-sh-ryo-table")
# The reference uses the candidate's real Cargo graph, collector and verification code.
# The table implementation under comparison stays exactly as recorded by Git.
joined = Path("tmp")
(old / joined).mkdir(exist_ok=True)
for name in ("Cargo.toml", "Cargo.lock"):
    shutil.copy2(new / joined / name, old / joined / name)
shutil.copytree(new.parents[1] / "tools/perf/instrumentation/interface", reference / "tools/perf/instrumentation/interface",
                ignore=shutil.ignore_patterns("target"), dirs_exist_ok=True)
members = tomllib.loads((new / joined / "Cargo.toml").read_text())["workspace"]["members"]
for member in members:
    current = (new / joined / member).resolve()
    previous = old / current.relative_to(new)
    if current == new / new_pkg:
        target_prev = old / old_pkg if (old / old_pkg).exists() else previous
        target_prev.mkdir(parents=True, exist_ok=True)
        shutil.copy2(current / "Cargo.toml", target_prev / "Cargo.toml")
        for dev in ("benches", "tests"):
            shutil.copytree(current / dev, target_prev / dev, dirs_exist_ok=True)
    else:
        shutil.copytree(current, previous, ignore=shutil.ignore_patterns("target"), dirs_exist_ok=True)

# Adapt only the benchmark driver to the frozen callback and owned-batch API.
p = (old / old_pkg if (old / old_pkg).exists() else old / new_pkg) / "benches/suites/row_lookup.rs"
s = p.read_text()
binding = "use ryo_table::row_lookup::service as index;"
if s.count(binding) != 1:
    raise SystemExit("cannot locate the row_lookup workload binding")
s = s.replace(binding, "use self::baseline as index;")
# Synthetic workloads generate keys by ordinal. Use the original callback build
# directly, so neither arm is charged for an artificial temporary Vec.
s, generated = re.subn(
    r"indexes\.build\(\s*\(0\.\.count\)\.map\((ordinal_key|adjacent_key)\),",
    r"indexes.build_generated(count, \1,",
    s,
)
if generated != 3:
    raise SystemExit(f"expected three generated workload sites, found {generated}")
s += """
mod baseline {
    pub(super) use ryo_table::row_lookup::service::{get, give_back, key_of};
    use instrumentation::{Instruments, MeasurementCount, count_literal};
    use ryo_table::{ColumnIndex, IndexKey, IndexSpare, row_lookup::service};

    pub struct IndexBuilder<I>(I);

    impl<I: Instruments> IndexBuilder<I> {
        pub(super) fn new(instruments: I) -> Self {
            Self(instruments)
        }

        pub(super) fn build_generated(
            &self,
            count: u32,
            key: impl Fn(u32) -> IndexKey,
            spare: &mut IndexSpare,
        ) -> ColumnIndex {
            service::build((0..count).len().into(), |row| key(u32::from(row)), spare)
        }

        pub(super) fn build(
            &self,
            keys: std::vec::IntoIter<IndexKey>,
            spare: &mut IndexSpare,
        ) -> ColumnIndex {
            // The historical entry point accepts the capture's owned vector.
            let keys: Vec<_> = keys.collect();
            let rows = keys.len();
            let count = u64::try_from(rows).expect("reference row count");
            let start = self.0.enter(instrumentation::point_literal(b"table.row_lookup.build"));
            let index = service::from_keys(rows.into(), keys, spare);
            self.0.leave(start, &[
                MeasurementCount { name: count_literal(b"rows_in"), value: count.into() },
                MeasurementCount { name: count_literal(b"rows_out"), value: count.into() },
            ]);
            index
        }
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
