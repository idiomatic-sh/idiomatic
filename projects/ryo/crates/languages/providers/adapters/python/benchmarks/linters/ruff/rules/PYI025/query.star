load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = "collections.abc"), a.has(field("name", "identifier", text = "Set")).no(field("asname", "identifier"))).no(child("dot")).emit(a)

def arm1():
    b = field("asname", "identifier")
    return select.ast("import-from").has(field("module", "identifier", text = "collections.abc"), field("names", "alias").has(field("name", "identifier", text = "Set"), b)).no(child("dot")).has(b.text.is_(not_("AbstractSet"))).emit(b)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI025"]),
)
