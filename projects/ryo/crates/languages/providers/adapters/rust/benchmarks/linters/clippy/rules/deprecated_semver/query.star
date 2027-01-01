def arm0():
    a = select.ast("attr")
    val = child("string")
    key = prior("ident", text = "since")
    return a.has(child("token-tree-meta").has(child("token-tree").has(val.has(prior("eq").has(key))))).has(a.decoration_target.is_("deprecated"), val.string_decoded.matches(not_(r"^(?:TBD|CURRENT_RUSTC_VERSION|(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)(?:-(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?)$"))).emit(key).span(key, val)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::deprecated_semver,clippy::correctness,clippy::all"),
)
