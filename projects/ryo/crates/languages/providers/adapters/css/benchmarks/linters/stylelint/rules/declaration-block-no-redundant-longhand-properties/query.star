load("css/stylelint/stylelint-directives.star", "suppress")

QUAD_LONGHANDS = [
    ("margin-top", "margin-right", "margin-bottom", "margin-left"),
    ("padding-top", "padding-right", "padding-bottom", "padding-left"),
    ("top", "right", "bottom", "left"),
    ("border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"),
]

PAIR_LONGHANDS = [
    ("overflow-y", "overflow-x"),
    ("overflow-x", "overflow-y"),
    ("column-gap", "row-gap"),
    ("row-gap", "column-gap"),
    ("justify-content", "align-content"),
    ("align-content", "justify-content"),
    ("justify-items", "align-items"),
    ("align-items", "justify-items"),
    ("justify-self", "align-self"),
    ("align-self", "justify-self"),
    ("flex-wrap", "flex-direction"),
    ("flex-direction", "flex-wrap"),
    ("margin-block-end", "margin-block-start"),
    ("margin-inline-end", "margin-inline-start"),
    ("padding-block-end", "padding-block-start"),
    ("padding-inline-end", "padding-inline-start"),
    ("inset-block-end", "inset-block-start"),
    ("inset-inline-end", "inset-inline-start"),
    ("grid-column-end", "grid-column-start"),
    ("grid-row-end", "grid-row-start"),
]

def quad_arm(p1, p2, p3, p4):
    d1 = child("declaration")
    d2 = child("declaration")
    d3 = child("declaration")
    d4 = child("declaration")
    f = contains("function")
    return select.ast("block").has(
        d1.has(d1.static_name.matches("(?i)^" + p1 + "$")).no(field("important")),
        d2.has(d2.static_name.matches("(?i)^" + p2 + "$")).no(field("important")),
        d3.has(d3.static_name.matches("(?i)^" + p3 + "$")).no(field("important")),
        d4.has(d4.static_name.matches("(?i)^" + p4 + "$")).no(field("important")),
    ).no(f.has(f.static_name.matches(r"(?i)^var$"))).emit(d4)

def pair_arm(cur, prev):
    d1 = child("declaration")
    d2 = child("declaration")
    f = contains("function")
    return select.ast("block").has(
        d1.has(d1.static_name.matches("(?i)^" + prev + "$")).no(field("important")).first(),
        d2.has(d2.static_name.matches("(?i)^" + cur + "$")).no(field("important"), f.has(f.static_name.matches(r"(?i)^var$"))),
        d2.start.is_(gt(d1.start)),
    ).emit(d2)

QUERY = query(
    [quad_arm(p1, p2, p3, p4) for (p1, p2, p3, p4) in QUAD_LONGHANDS] +
    [pair_arm(cur, prev) for (cur, prev) in PAIR_LONGHANDS],
    suppress = suppress(["declaration-block-no-redundant-longhand-properties"]),
)
