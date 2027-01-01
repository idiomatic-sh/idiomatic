load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    coords = field("attribute", "attribute", static_name = "coords")
    return e.has(coords).no(field("attribute", "attribute", static_name = "shape")).has(e.qualified_name.is_("html:area"), coords.string_decoded.matches(not_(r"^\s*[+-]?\d+\s*(?:,\s*[+-]?\d+\s*){3}$"))).emit(coords)

def arm1(branch):
    e = select.ast("element")
    shape = field("attribute", "attribute", static_name = "shape")
    coords = field("attribute", "attribute", static_name = "coords")
    base = e.has(shape.first(), coords).has(e.qualified_name.is_("html:area"))
    if branch == 0:
        return base.has(lower(shape.string_decoded).is_(["rect", "rectangle"]), coords.string_decoded.matches(not_(r"^\s*[+-]?\d+\s*(?:,\s*[+-]?\d+\s*){3}$"))).emit(coords)
    elif branch == 1:
        return base.has(lower(shape.string_decoded).is_(["circle", "circ"]), coords.string_decoded.matches(not_(r"^\s*[+-]?\d+\s*,\s*[+-]?\d+\s*,\s*\+?\d+\s*$"))).emit(coords)
    else:
        return base.has(lower(shape.string_decoded).is_(["poly", "polygon"]), coords.string_decoded.matches(not_(r"^\s*[+-]?\d+\s*,\s*[+-]?\d+(?:\s*,\s*[+-]?\d+\s*,\s*[+-]?\d+){2,}\s*$"))).emit(coords)

QUERY = query(
    [arm0()] + [arm1(branch) for branch in range(3)],
    suppress = suppress(["area-coords"]),
)
