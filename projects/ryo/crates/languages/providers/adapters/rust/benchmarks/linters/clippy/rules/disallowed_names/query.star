def arm0():
    n = field("name", "name", text = ["foo", "baz", "quux"])
    return select.glob("**", path_matches = not_(r"(?:^|/)tests/")).ast("ident-pat").has(n).no(ancestor(["fn", "module"]).has(child("attr").has(child("path-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "test"))).no(child("path"))))), ancestor(["fn", "module"]).has(child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test")))), ancestor("fn-ptr-type"), ancestor("fn").no(child("block-expr"))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::disallowed_names,clippy::style,clippy::all"),
)
