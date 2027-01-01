load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = parent("call")
    f = field("func", "name")
    return select.ast("generator-exp").has(field("elt", "tuple").no(field("elts", "starred")).count(field("elts"), 2), parent("call-arguments").has(c.has(f))).no(after(), before()).has(f.static_name.is_("dict")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["C402"]),
)
