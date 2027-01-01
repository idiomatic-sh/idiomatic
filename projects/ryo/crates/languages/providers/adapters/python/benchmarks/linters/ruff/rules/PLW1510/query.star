load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_("subprocess.run")).emit(f)

def arm1():
    kw = select.ast("keyword")
    f = field("func", ["name", "attribute"])
    return kw.has(parent("call-arguments").has(parent("call").has(f)), field("arg", "identifier")).has(f.qualified_name.is_("subprocess.run"), kw.static_name.is_("check")).emit(f)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["PLW1510"]),
)
