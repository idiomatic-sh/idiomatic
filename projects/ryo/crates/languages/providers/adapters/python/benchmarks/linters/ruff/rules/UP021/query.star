load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = select.ast("keyword")
    a = field("arg", "identifier")
    f = field("func", ["name", "attribute"])
    return kw.has(a, parent("call-arguments").has(parent("call").has(f))).has(f.qualified_name.is_("subprocess.run"), kw.static_name.is_("universal_newlines")).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["UP021"]),
)
