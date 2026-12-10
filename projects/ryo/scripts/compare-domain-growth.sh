#!/usr/bin/env bash
# Build two locked package benches, then qualify their named subjects on one allowed CPU.
# Linux lists both masks in ascending order as comma-separated single CPUs or ranges.
select_cpu() {
  local allowed=$1 isolated=$2 permitted reserved first
  local -a allowed_ranges isolated_ranges
  [[ -n $allowed ]] || { echo "The process has no allowed CPU." >&2; return 1; }
  IFS=, read -ra allowed_ranges <<< "$allowed"
  IFS=, read -ra isolated_ranges <<< "$isolated"
  for permitted in "${allowed_ranges[@]}"; do
    for reserved in "${isolated_ranges[@]}"; do
      first=${permitted%-*}
      if (( ${reserved%-*} > first )); then first=${reserved%-*}; fi
      if (( first <= ${permitted##*-} && first <= ${reserved##*-} )); then
        echo "$first"
        return
      fi
    done
  done
  echo "${allowed%%[-,]*}"
}

# Expose the selector to the CI unit tests without building a package.
if [[ ${BASH_SOURCE[0]} != "$0" ]]; then return; fi
set -euo pipefail
shopt -s inherit_errexit
if [[ $# != 2 ]]; then
  echo "usage: $0 PACKAGE REFERENCE_COMMIT" >&2
  exit 2
fi
pkg=$1
ref=$2
root=$(git rev-parse --show-toplevel)
if [[ -n $(git -C "$root" status --porcelain --untracked-files=all) ]]; then
  echo "Commit or stash changes before attributing package timings to HEAD." >&2
  exit 1
fi
if ! git -C "$root" cat-file -e "$ref^{commit}"; then
  echo "Fetch reference commit $ref before running this offline comparison." >&2
  exit 1
fi
if [[ $(git -C "$root" rev-parse --verify "$ref^{commit}") != "$ref" ]]; then
  echo "Specify the full immutable reference commit ID." >&2
  exit 1
fi
for command in taskset prlimit timeout; do
  command -v "$command" >/dev/null || { echo "Linux qualification requires $command" >&2; exit 1; }
done
[[ -r /proc/self/status && -r /dev/urandom ]] || { echo "Linux affinity and random stack positions are required" >&2; exit 1; }
# Table and symbols have a standalone package at their frozen commits. Later crates were
# measured in the original engine, so their dossiers build the real historical calls.
case $pkg in
  idiomatic-sh-ryo-table) operations='&OPERATIONS' ;;
  idiomatic-sh-ryo-symbols) operations=SUBJECTS ;;
  idiomatic-sh-ryo-tree|idiomatic-sh-ryo-relations|idiomatic-sh-ryo-operators|idiomatic-sh-ryo-ryoql|idiomatic-sh-ryo-plan|idiomatic-sh-ryo-programs)
    operations=
    [[ $ref == 2a207464cebad3f30235abc5c9276de4bc6a1e9e ]] || {
      echo "The original engine reference driver uses build 139." >&2; exit 2;
    } ;;
  *) echo "Unknown domain qualification $pkg" >&2; exit 2 ;;
esac
candidate_commit=$(git -C "$root" rev-parse HEAD)
scratch=$(mktemp -d)
receipt=$(mktemp -d)
echo "Package growth receipt: $receipt/comparison.txt"
cleanup() {
  local result=$?
  set +e
  if [[ -n ${entry:-} && -f $scratch/reference/$legacy/stock_worker.rs ]]; then
    git -C "$scratch/reference" restore -- "$legacy/performance.rs"
    rm -f "$scratch/reference/$legacy/stock_worker.rs"
  fi
  if [[ -d $scratch/candidate ]]; then git -C "$root" worktree remove "$scratch/candidate"; fi
  if [[ -f $scratch/reference/.git ]]; then git -C "$root" worktree remove "$scratch/reference"; fi
  if [[ -d $scratch/historical ]]; then rm -rf -- "$scratch/historical"; fi
  rmdir "$scratch"
  exit "$result"
}
trap cleanup EXIT
if [[ -n $operations ]]; then git -C "$root" worktree add --quiet --detach "$scratch/reference" "$ref"; fi
git -C "$root" worktree add --quiet --detach "$scratch/candidate" "$candidate_commit"

# Use the same Cargo config and rustup toolchain for both arms and separate build directories.
cd "$scratch/candidate"
artifact() {
  local manifest="$1/projects/ryo/Cargo.toml"
  local id
  id=$(cargo metadata --manifest-path "$manifest" --locked --offline --no-deps --format-version 1 |
    jq -er --arg pkg "$pkg" '.packages[] | select(.name == $pkg) | .id')
  CARGO_TARGET_DIR="$1/target" cargo bench --manifest-path "$manifest" --locked --offline \
    -p "$pkg" --bench performance --no-run --message-format=json >"$receipt/$2.jsonl"
  jq -ser --arg id "$id" '[.[] | select(.reason == "compiler-artifact" and .package_id == $id and
    .target.name == "performance" and .target.kind == ["bench"]) | .executable | select(. != null)] |
    if length == 1 then .[0] else error("expected one package bench executable") end' "$receipt/$2.jsonl"
}
# Both original registrations must use the same native timing library and collector.
native_version() {
  cargo metadata --manifest-path "$1" --format-version 1 --locked --offline |
    jq -er '[.packages[] | select(.name == "divan") | .id] | unique | if length == 1 then .[0] else error("expected one native Divan version") end'
}
pkg_dir() {
  local worktree="$1"
  local short="${pkg#idiomatic-sh-ryo-}"
  if [[ $pkg == idiomatic-sh-ryo-table && -d "$worktree/projects/ryo/crates/kernel/table/interface" ]]; then
    echo "projects/ryo/crates/kernel/table/interface"
  elif [[ -d "$worktree/projects/ryo/crates/kernel/$short" ]]; then
    echo "projects/ryo/crates/kernel/$short"
  else
    echo "projects/ryo/crates/domain/$pkg"
  fi
}
collector_path() {
  if [[ -f "$1/tools/perf/runners/replay/src/collector.rs" ]]; then
    echo "tools/perf/runners/replay/src/collector.rs"
  else
    echo "projects/ryo/tools/benchmark/src/collector.rs"
  fi
}
divan=$(native_version "$scratch/candidate/projects/ryo/Cargo.toml")
cand_collector=$(collector_path "$scratch/candidate")
cand_pkg_dir=$(pkg_dir "$scratch/candidate")
if [[ -n $operations ]]; then
  # The frozen binaries predate the stock worker entry point. Preserve their registered functions.
  legacy="$(pkg_dir "$scratch/reference")/benches"
  entry=$scratch/reference/$legacy/performance.rs
  worker=tools/perf/runners/replay/src/benches/worker.rs
  if ! grep -q -- '--stock-worker' "$entry"; then
    [[ ! -e $scratch/reference/$legacy/stock_worker.rs ]]
    cp "$worker" "$scratch/reference/$legacy/stock_worker.rs"
    awk -v ops="$operations" '
      /^mod suites;/ { print "use ryo_replay::sample; mod stock_worker;"; modules++ }
      {print}
      /^fn main[(][)] -> .*[{]$/ {
        print "    if std::env::args().nth(1).as_deref() == Some(\"--stock-worker\") { stock_worker::run(" ops ", SIZE, env!(\"CARGO_CRATE_NAME\"), std::io::stdin().lock())?; return Ok(()); }"
        mains++
      }
      END { if (modules != 1 || mains != 1) exit 1 }
    ' "$entry" >"$receipt/reference-entry.rs"
    cp "$receipt/reference-entry.rs" "$entry"
    git -C "$scratch/reference" diff -- "$legacy/performance.rs" > "$receipt/reference-entry.patch"
    cp "$worker" "$receipt/stock_worker.rs"
  fi
  if [[ $(native_version "$scratch/reference/projects/ryo/Cargo.toml") != "$divan" ]]; then
    echo "Native Divan source differs across arms" >&2; exit 1
  fi
  ref_collector=$(collector_path "$scratch/reference")
  cmp "$scratch/reference/$ref_collector" "$scratch/candidate/$cand_collector" || { echo "Native pilot clock source differs across arms" >&2; exit 1; }
  reference=$(artifact "$scratch/reference" reference)
else
  archive=$cand_pkg_dir/benches/archive
  archive_command=build
  case $pkg in
    idiomatic-sh-ryo-relations) archive_command=build-relations ;;
    idiomatic-sh-ryo-ryoql) archive_command=build-ryoql ;;
  esac
  cargo +1.100.0 bench --manifest-path projects/ryo/Cargo.toml --offline --locked -p idiomatic-sh-ryo-replay --bench archive -- "$archive_command" "$scratch/historical"
  reference=$scratch/historical/performance
  [[ -x $reference ]]
  if [[ $(native_version "$scratch/historical/client/Cargo.toml") != "$divan" ]]; then
    echo "Native Divan source differs across arms" >&2; exit 1
  fi
  cp "$scratch/historical/client/Cargo.lock" "$receipt/reference.Cargo.lock"
  sha256sum "$archive"/sources/* tools/perf/runners/replay/benches/archive/{growth,main,process}.rs >"$receipt/reference-source.sha256"
  if [[ $pkg == idiomatic-sh-ryo-ryoql ]]; then
    fixtures=$cand_pkg_dir/tests/fixtures/check/django
    diff --recursive "$fixtures" "$scratch/historical/client/django"
    find "$fixtures" -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum >"$receipt/reference-fixtures.sha256"
  fi
fi
candidate=$(artifact "$scratch/candidate" candidate)
mask=$(awk '/^Cpus_allowed_list:/ {print $2}' /proc/self/status)
isolated=
if [[ -r /sys/devices/system/cpu/isolated ]]; then
  isolated=$(< /sys/devices/system/cpu/isolated)
fi
cpu=$(select_cpu "$mask" "$isolated")
{
  echo "package=$pkg reference=$ref candidate=$(git rev-parse HEAD) cpu=$cpu allowed=$mask isolated=${isolated:-none}"
  echo "native=$divan"
  sha256sum "$cand_collector"
  rustc -Vv
  sha256sum "$reference" "$candidate"
  taskset -c "$cpu" "$candidate" --compare-growth "$reference"
} | tee "$receipt/comparison.txt"
