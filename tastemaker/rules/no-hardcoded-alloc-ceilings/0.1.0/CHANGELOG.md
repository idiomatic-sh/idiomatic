# no-hardcoded-alloc-ceilings 0.1.0

- Added `no-hardcoded-alloc-ceilings@0.1.0` forbidding hardcoded non-zero upper-bound ceilings (`<= N` / `< N`, `N >=` / `N >`, or named numeric budget constants) inside allocation benchmarks and allocation tests (`benches/allocations/**`, `tests/allocations*`), while allowing exact `== 0` / `<= 0` / `<= before.curr_bytes` leak and zero-allocation invariants. Non-zero allocation budgets belong in Asymptote BMF ratchets (`output = "bmf"`).
