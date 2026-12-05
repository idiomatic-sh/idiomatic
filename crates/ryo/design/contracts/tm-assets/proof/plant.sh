#!/bin/bash
# plant.sh: copies the stub workspace (stubs-base) to stubs-plant, plants one violation per refused arm of the new rules,
# runs tm check there and prints the findings by rule and file:line. stubs-base stays clean.
set -euo pipefail
D=/workspaces/idiomatic-target/ryo-tm-drafts
rm -rf "$D/stubs-plant"; cp -a "$D/stubs-base" "$D/stubs-plant"; cd "$D/stubs-plant"
C=crates
# static-domain-interfaces: qualified Arc<dyn>, imported Box<dyn>, own-crate dyn inside a domain crate
cat > $C/application/idiomatic-sh-ryo-execute/src/plant_dyn.rs <<'EOF'
use ryo_table::TableRead;
pub struct Holder { pub store: std::sync::Arc<dyn ryo_table::StoreFactory<Store = ()>> }
pub fn reader() -> Box<dyn TableRead> { todo!() }
pub fn sink(fill: &mut dyn ryo_table::TableFill, rows: &mut dyn ryo_relations::RowWriter) {}
EOF
cat > $C/domain/idiomatic-sh-ryo-tree/src/tree_read/plant.rs <<'EOF'
pub fn own(tree: &dyn crate::TreeRead) {}
EOF
# test-only-features: a normal dependency, a target dependency and a default feature
cat >> $C/edges/idiomatic-sh-ryo/Cargo.toml <<'EOF'

[target.'cfg(unix)'.dependencies]
idiomatic-sh-ryo-table = { path = "../../domain/idiomatic-sh-ryo-table", features = ["fixtures"] }

[features]
default = ["idiomatic-sh-ryo-store/crossings"]
EOF
sed -i 's|^idiomatic-sh-ryo-store = { path = "../../outbound/idiomatic-sh-ryo-store" }|idiomatic-sh-ryo-store = { path = "../../outbound/idiomatic-sh-ryo-store", features = ["crossings"] }|' $C/edges/idiomatic-sh-ryo/Cargo.toml
# kind-suffix (concept): a suffixed and a misnamed concept interface
mkdir -p $C/domain/idiomatic-sh-ryo-symbols/src/spelling $C/domain/idiomatic-sh-ryo-tree/src/walker
printf 'pub trait SpellingPort {\n    fn spell(&self) -> u32;\n}\n' > $C/domain/idiomatic-sh-ryo-symbols/src/spelling/interface.rs
printf 'pub trait Walking {\n    fn walk(&self) -> u32;\n}\n' > $C/domain/idiomatic-sh-ryo-tree/src/walker/interface.rs
# interface-shape: a second root, a default body and a free function in a domain interface
mkdir -p $C/domain/idiomatic-sh-ryo-plan/src/budget
cat > $C/domain/idiomatic-sh-ryo-plan/src/budget/interface.rs <<'EOF'
pub trait Budget {
    fn left(&self) -> u32 { 0 }
}
pub trait Spending {
    fn spend(&self, amount: u32);
}
pub fn total() -> u32 { 0 }
EOF
# env-beside-struct: (a) in types.rs, (b) a second env, (c) a method, (d) a second type parameter
printf 'pub trait StrayEnv: Send + Sync {\n    type A;\n}\n' >> $C/domain/idiomatic-sh-ryo-programs/src/load/types.rs
printf 'pub trait ExtraEnv: Send + Sync {\n    type B;\n}\n' >> $C/domain/idiomatic-sh-ryo-programs/src/load/service.rs
sed -i 's|    type Compare: ryo_operators::Compare + Send + Sync;|    type Compare: ryo_operators::Compare + Send + Sync;\n    fn compare(\&self) -> Self::Compare;|' $C/domain/idiomatic-sh-ryo-plan/src/lower/service.rs
sed -i 's|^pub struct CheckService<E> { _private: (E,) }|pub struct CheckService<E, X> { _private: (E, X) }|' $C/domain/idiomatic-sh-ryo-ryoql/src/check/service.rs
# no-cell-copies: one per refused scenario in execute, and the same file in the store (excluded)
cat > $C/application/idiomatic-sh-ryo-execute/src/plant_cells.rs <<'EOF'
use ryo_table::CellWord;
pub struct Scratch { keys: Vec<CellWord> }
pub fn words(n: usize) -> Box<[ryo_table::CellWord]> { todo!() }
pub fn keys<R: ryo_table::TableRead, W: ryo_table::TableWrite>(r: &R, w: &mut W, n: usize) {
    let c = r.column(ryo_table::ColumnNumber(0));
    let mut keys = Vec::<CellWord>::with_capacity(n);
    keys.push(c.at(ryo_table::RowNumber(0)));
    w.column(&keys);
}
pub fn fill_one(fill: &mut dyn ryo_table::TableFill) {
    let mut col = fill.take();
    col.push(CellWord(7));
}
pub fn twice<S: ryo_table::Tables>(store: &S, t: &S::Table) {
    let r = store.read(t);
    let s = r.clone();
}
pub fn carry(subjects: &ryo_operators::AdmittedSubjects) -> usize { subjects.0.to_vec().len() }
pub fn gather<C: ryo_table::ColumnRead>(cur: C, n: u32) -> usize {
    (0..n).map(|i| cur.at(ryo_table::RowNumber(i))).collect::<Vec<_>>().len()
}
EOF
cp $C/application/idiomatic-sh-ryo-execute/src/plant_cells.rs $C/outbound/idiomatic-sh-ryo-store/src/plant_cells.rs
/workspaces/ryo-reference-images/2a207464c/tm check --format json 2>/dev/null | python3 -c '
import json,sys,collections
d=json.load(sys.stdin); by=collections.defaultdict(list)
for f in d["findings"]: by[f["rule"]].append("%s:%s"%(f["path"],f["line"]))
for r in sorted(by):
    print("%s: %d" % (r, len(by[r])))
    for x in by[r]: print("   ", x)
print("total:", len(d["findings"]))
'
