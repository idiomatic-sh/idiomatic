# no-unbounded-fs-read

## 0.1.0

Report uses of std::fs::read and read_to_string in production, including grouped, renamed, module and wildcard imports. Preserve File::open and bounded reads through Read. The remedy checks one extra byte to distinguish an oversize file from an exact fit.
