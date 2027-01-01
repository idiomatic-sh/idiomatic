def arm0():
    val = contains("string", matches = "cargo-clippy|\\\\")
    return select.ast("cfg-atom").has(
        child("ident", matches = r"^(?:r#)?feature$"),
        val,
    ).has(val.string_decoded.is_("cargo-clippy"))

def unless0():
    ca = contains("cfg-atom")
    return select.ast("cfg-attr-meta").count(
        child(["path-meta", "token-tree-meta", "key-value-meta", "unsafe-meta", "cfg-meta", "cfg-attr-meta"]),
        gt(1),
    ).has(ca).emit(ca)

QUERY = query(
    arm0(),
    unless = unless0(),
    suppress = suppress_scoped("clippy::deprecated_clippy_cfg_attr,clippy::suspicious,clippy::all"),
)
