# Run from the candidate root with REPLAY_GATE_CONFIG naming the verified replay config.
set -euo pipefail
C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts
# Import only the gate owner's reviewed Bash recipes, in dependency order.
blocks() {
  awk -v start="$2" -v stop="$3" '
    index($0, start) == 1 {active=1}
    index($0, stop) == 1 {active=0}
    active && /^```bash$/ {inside=1; next}
    active && /^```$/ {inside=0; next}
    active && inside {print}
  ' "$1"
}
script=$(mktemp)
blocks "$C/gate-outcome.md" '### 8.1 ' '### 8.2 ' | sed -n '/^gate_window() (/ , /^)/p' > "$script"
blocks "$C/gate-nocopy.md" '### 8.1 ' '## 9.' >> "$script"
for entry in gate_window price_g1 price_g3 symbols clocks install_g6 landing_nocopy; do
  grep -q "^${entry}()" "$script"
done
echo 'printf "%s\n" "$OUTDIR" > "$1"' >> "$script"
bash "$script" "$1"
