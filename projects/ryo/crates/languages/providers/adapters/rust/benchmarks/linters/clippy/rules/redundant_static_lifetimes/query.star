def arm0():
    t = child("lifetime", text = "'static")
    return select.ast(["const", "static"]).has(
        field("ty", ["ref-type", "tuple-type", "array-type", "slice-type"]).has(
            contains("ref-type").has(t).no(child(["ref-type", "paren-type"])),
        ),
    ).no(parent("assoc-item-list")).emit(t)

def arm1():
    t = child("lifetime", text = "'static")
    return select.ast(["const", "static"]).has(
        field("ty", "ref-type").has(t).no(child(["ref-type", "paren-type"])),
    ).no(parent("assoc-item-list")).emit(t)

def arm2():
    t = child("lifetime-ident", text = "'static")
    return select.ast("macro-call").has(
        contains("token-tree").has(
            child("l-curly"),
            t.has(prior("amp").has(prior("colon").has(prior("ident").has(prior(["const-kw", "static-kw"]))))),
        ),
    ).emit(t)

def unless_dyn_or_fn():
    t = child("lifetime", text = "'static")
    return select.ast("ref-type").has(t, contains(["dyn-trait-type", "fn-ptr-type"])).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    unless = unless_dyn_or_fn(),
    suppress = suppress_scoped("clippy::redundant_static_lifetimes,clippy::style,clippy::all"),
)
