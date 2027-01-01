def arm0():
    n = select.ast("attr")
    b = child("ident", text = "restriction")
    a = prior("ident", text = "clippy")
    return n.has(child("token-tree-meta").has(child("token-tree").has(b.has(prior("colon").has(prev("colon").has(a)))))).has(n.decoration_target.matches(r"^(warn|deny|forbid|expect)$")).emit(a).span(a, b)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::blanket_clippy_restriction_lints,clippy::suspicious,clippy::all"),
)
