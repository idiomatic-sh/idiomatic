# Capture each recording fixture's request with the real tools from the integration checkout.
set -euo pipefail
root=$PWD
ops=crates/ryo/crates/domain/idiomatic-sh-ryo-operators
fixtures="$root/$ops/tests/fixtures/profile"
test -s "$fixtures/inventory"
cd "$root/crates/ryo"
suite="$CAP/points"
mkdir "$suite"
while IFS= read -r name; do
  case_dir="$fixtures/$name"
  out="$suite/$name"
  mkdir "$out"
  cp "$case_dir/points" "$out/points"
  cp "$case_dir/stops.json" "$out/stops.json"
  args=(query run --root "$case_dir/files" --text "$(cat "$case_dir/query.ryoql")")
  taskset -c 4 ryo "${args[@]}" > "$out/off.answer" 2> "$out/off.meter"
  taskset -c 4 ryo-profile "${args[@]}" > "$out/combined.answer" 2> "$out/combined.meter"
  for tool in allocations heap; do
    taskset -c 4 ryo-profile-alloc --tool "$tool" "${args[@]}" > "$out/$tool.answer" 2> "$out/$tool.meter"
  done
  taskset -c 4 valgrind --tool=callgrind --collect-atstart=no --callgrind-out-file="$out/callgrind" \
    ryo-profile --tool instructions "${args[@]}" > "$out/instructions.answer" 2> "$out/instructions.meter"
  mkfifo "$out/control"
  taskset -c 4 perf record -D -1 --control="fifo:$out/control" -e cpu-clock:u -F 999 -g -o "$out/perf.data" -- \
    ryo-profile --tool samples --perf-control "$out/control" "${args[@]}" > "$out/samples.answer" 2> "$out/samples.meter"
  perf script -i "$out/perf.data" > "$out/perf-script"
  if ! perf stat -e cycles,instructions,cache-misses,branch-misses true 2> "$out/pmu-check"; then
    cp "$out/pmu-check" "$out/pmu-refusal"
  fi
  python3 "$C/domain/operators/verify-points.py" "$out"
done < "$fixtures/inventory"
