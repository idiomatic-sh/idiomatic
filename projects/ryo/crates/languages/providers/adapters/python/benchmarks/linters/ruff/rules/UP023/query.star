load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    return select.ast("import").has(a.has(field("name", "identifier", text = "xml.etree.cElementTree"), field("asname", "identifier"))).emit(a)

def arm1():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "xml.etree"), a.has(field("name", "identifier", text = "cElementTree"), field("asname", "identifier"))).no(child("dot")).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        select.ast("import-from").has(field("module", "identifier", text = "xml.etree.cElementTree")).no(child("dot")),
    ],
    suppress = suppress(["UP023"]),
)
