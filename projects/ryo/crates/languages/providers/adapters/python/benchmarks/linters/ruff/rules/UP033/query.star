load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = select.ast("keyword")
    v = field("value", "constant")
    a = parent("call-arguments")
    f = field("func", ["name", "attribute"])
    return kw.has(field("arg", "identifier"), v, a.has(parent("call").has(f, parent("decorator").has(parent(["function-def", "async-function-def"]))))).no(after(), before()).has(f.qualified_name.is_("functools.lru_cache"), kw.static_name.is_("maxsize"), v.text.is_("None")).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["UP033"]),
)
