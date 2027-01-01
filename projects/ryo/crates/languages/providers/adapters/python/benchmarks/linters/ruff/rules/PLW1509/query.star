load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = select.ast("keyword")
    f = field("func", ["name", "attribute"])
    v = field("value")
    return kw.has(parent("call-arguments").has(parent("call").has(f)), field("arg", "identifier"), v).has(f.qualified_name.is_("subprocess.Popen"), kw.static_name.is_("preexec_fn"), v.text.is_(not_("None")))

QUERY = query(
    arm0(),
    suppress = suppress(["PLW1509"]),
)
