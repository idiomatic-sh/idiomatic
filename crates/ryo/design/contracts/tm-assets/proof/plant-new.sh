#!/bin/bash
# plant-new.sh (bead ryo-fmx3.1.13.23.4.138): the stub workspace with `no-public-options` 0.3.0 over every source file and the
# placements of stubs-specs.tastemaker.toml (nu-hex places use-case 0.1.4, so `use-case-ports` 0.2.0); the report keeps those two rules; checked clean first, then with
# one planted violation per refused arm. stubs-base stays clean.
set -euo pipefail
D=/workspaces/idiomatic-target/ryo-tm-drafts
P=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/tm-assets/proof
TM=/workspaces/ryo-reference-images/2a207464c/tm
rm -rf "$D/stubs-new"; cp -a "$D/stubs-base" "$D/stubs-new"; cd "$D/stubs-new"
python3 - "$P/stubs-specs.tastemaker.toml" > tastemaker.toml <<'PY'
import sys
s = open(sys.argv[1]).read().rstrip()
assert s.endswith("]")
print(s[:-1] + '  { rule = "idiomatic.arch/no-public-options", include = ["crates/**/src/**/*.rs"], params = { internal-crates = [] } },\n]')
PY
sed 's/^no-vacuous-tests = /no-public-options = "0.3.0"\nno-vacuous-tests = /' "$D/stubs-spec/tastemaker.lock" > tastemaker.lock
report() { { "$TM" check --format json 2>/dev/null || true; } | python3 -c '
import json,sys,collections
d=json.load(sys.stdin); keep=("no-public-options","use-case-ports")
f=[x for x in d["findings"] if any(k in x["rule"] for k in keep)]
by=collections.defaultdict(list)
for x in f: by[x["rule"]].append("%s:%s"%(x["path"],x.get("line","")))
for r in sorted(by):
    print("%s: %d" % (r, len(by[r])))
    for y in by[r]: print("   ", y)
print("total:", len(f))
'; }
echo "== clean stubs"; report
C=crates
cat > $C/application/idiomatic-sh-ryo-execute/src/plant_options.rs <<'RS'
pub struct Plain { pub limit: Option<u32>, pub values: Vec<Option<u32>> }
pub fn find(name: u32) -> Option<u32> { Some(name) }
pub trait Reads { fn all(&self, limit: std::option::Option<u32>) -> u32; }
fn private_find(name: u32) -> Option<u32> { Some(name) }
pub(crate) fn restricted(name: u32) -> Option<u32> { Some(name) }
RS
echo 'pub mod plant_options;' >> $C/application/idiomatic-sh-ryo-execute/src/lib.rs
U=$C/application/idiomatic-sh-ryo-execute/src/inbound/use_cases/scan/use_case.rs
cat >> $U <<'RS'
pub struct HeldPort<N> { languages: N }
impl<N: ryo_language::LanguagePort> HeldPort<N> { pub fn languages(&self) -> &N { &self.languages } }
RS
echo "== planted"; report
