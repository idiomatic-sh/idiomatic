load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(child("start-tag")).no(child("end-tag")).has(e.static_name.is_(not_(["area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track", "wbr"])), e.qualified_name.matches(r"^html:"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-implicit-close"]),
)
