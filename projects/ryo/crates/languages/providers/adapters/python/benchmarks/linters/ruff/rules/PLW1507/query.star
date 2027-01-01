load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    env = select.ast(["name", "attribute"])
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return env.has(parent("call-arguments").has(c.has(f))).no(after(), before()).has(f.qualified_name.is_("copy.copy"), env.qualified_name.is_("os.environ")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["PLW1507"]),
)
