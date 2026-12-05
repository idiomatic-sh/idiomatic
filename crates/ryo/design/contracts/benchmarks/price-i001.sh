set -eu
E=/workspaces/ryo-poc-evidence/next/build
export GATE_CONFIG="$E/join-split/gate-paths-1cpu.conf" TIP_PYTHON_PACK
j=$(mktemp -d "$E/one-rule.XXXXXXXX")
cp -R "$E/join-split/scripts" "$j/scripts"
for rule in I001 F631; do python3 -I "$j/scripts/js-one-rule-cg.py" fastapi "$rule"; done
r="$j/runs/one-rule"
cmp "$r/fastapi-I001/c63/findings.jsonl" "$r/fastapi-I001/tree139/findings.jsonl"
test "$(wc -l < "$r/fastapi-I001/tree139/findings.jsonl")" -eq 587
for arm in c63 tree139; do
  for rule in I001 F631; do grep -Fx 'rc 0' "$r/fastapi-$rule/$arm/cg.done"; done
  awk '/^summary:/ {v[++i]=$2; n++} END {if(n!=2) exit 1; print v[1]-v[2]}' \
    "$r/fastapi-I001/$arm/trace.cg" "$r/fastapi-F631/$arm/trace.cg"
done
python3 - "$j" <<'PY'
import json, os, sys
from pathlib import Path
j = Path(sys.argv[1])
sys.path.insert(0, str(j/'scripts'))
import price
pack, req, _ = price.inputs('fastapi', j)
request = json.loads(req.read_bytes())
request['selected_rules'] = ['I001']
(j / 'request.json').write_text(json.dumps(request))
PY
RAYON_NUM_THREADS=1 taskset -c 4 /usr/bin/time -f %e -o "$j/wall" \
  "$IMAGES/vec" "$TIP_PYTHON_PACK" "$j/request.json" "$j/findings.jsonl"
cmp "$j/findings.jsonl" "$r/fastapi-I001/tree139/findings.jsonl"

awk '/^summary:/ {v[++n]=$2} END {ir=v[1]-v[2]; print "I001 finishing Ir", ir; exit !(n==2 && ir>0 && ir<=413000000)}' \
  "$r/fastapi-I001/tree139/trace.cg" "$r/fastapi-F631/tree139/trace.cg"
awk 'NF==1 && $1 ~ /^[0-9]+([.][0-9]+)?$/ && $1>0 && $1<=0.22 {ok++} END {exit !(NR==1 && ok==1)}' "$j/wall"
