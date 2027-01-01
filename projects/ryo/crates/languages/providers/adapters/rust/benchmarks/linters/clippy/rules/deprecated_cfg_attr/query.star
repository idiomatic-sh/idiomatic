QUERY = query(
    select.ast("attr").has(child("cfg-attr-meta").has(child("cfg-atom", text = "rustfmt"), child("path-meta").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = r"^(rustfmt_skip|skip)$")))))).count(child(["path-meta", "token-tree-meta", "key-value-meta", "unsafe-meta", "cfg-meta", "cfg-attr-meta"]), 1)).no(child("bang")),
    suppress = suppress_scoped("clippy::deprecated_cfg_attr,clippy::complexity,clippy::all"),
)
