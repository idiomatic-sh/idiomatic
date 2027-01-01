load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = parent("element", static_name = not_(["area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track", "wbr"]))
    return select.ast("start-tag", ends_with = "/>").has(e).has(e.qualified_name.starts_with("html:"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-self-closing"]),
)
