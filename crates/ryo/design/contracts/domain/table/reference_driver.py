"""Overlay only the shared benchmark driver on the old package for an A/B run."""

import shutil, sys, subprocess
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
for f in (Path("Cargo.toml"), Path("Cargo.lock"), pkg / "Cargo.toml"):
    shutil.copy2(new / f, old / f)
for d in ("crates/benchmark/replay", pkg / "tests/fixtures", pkg / "benches"):
    shutil.copytree(new / d, old / d, dirs_exist_ok=True)
# Bench-only shim for the baseline's three-argument API. The old production src is unchanged.
p = old / pkg / "benches/suites/row_lookup.rs"
s = (
    p.read_text()
    .replace(
        "use ryo_table::row_lookup::service as row_lookup;",
        "use super::baseline as row_lookup;",
    )
    .replace(
        "use ryo_table::row_lookup::service as index;", "use self::baseline as index;"
    )
)
s += """
mod baseline {
    pub(super) use ryo_table::row_lookup::service::{get,give_back,take_keys};
    use ryo_table::{ColumnIndex,RowCount,RowNumber,IndexKey,IndexSpare,row_lookup::service};
    use ryo_measure::Instruments;
    pub(super) fn build<I: Instruments>(rows:RowCount, key:impl Fn(RowNumber)->IndexKey, spare:&mut IndexSpare, _: &I)->ColumnIndex{service::build(rows,key,spare)}
    pub(super) fn from_keys<I: Instruments>(rows:RowCount, keys:Vec<IndexKey>, spare:&mut IndexSpare, kit:&I)->ColumnIndex{
        let start=kit.enter("table.row_lookup.build".into());
        let count=u64::try_from(usize::from(rows)).expect("reference row count");
        let built=service::from_keys(rows,keys,spare);
        kit.leave(start, count.into(), count.into());
        built
    }
}
"""
p.write_text(s)
source = (old / pkg / "src").relative_to(reference)
if git("status", "--porcelain", "--untracked-files=all", "--", str(source)):
    raise SystemExit("reference sources changed")
