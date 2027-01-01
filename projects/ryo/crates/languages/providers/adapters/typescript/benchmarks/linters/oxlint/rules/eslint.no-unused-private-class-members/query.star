load("typescript/oxlint/eslint-directives.star", "suppress")

CLASS_OUTSIDE = ["class-expression", "class-declaration"]
READ_ANCESTORS = [
    "return-statement",
    "call-expression",
    "for-of-statement",
    "template-literal",
    "arrow-function-expression",
    "variable-declarator",
]

def arm0():
    n = field("key", "private-identifier")
    return select.ast("class-body").has(field("body", "property-definition").has(n)).emit(n)

def arm1():
    n = field("key", "private-identifier")
    return select.ast("class-body").has(field("body", "method-definition").has(n)).emit(n)

def unless_prop_used(usage):
    n = field("key", "private-identifier")
    return select.ast("class-body").has(field("body", "property-definition").has(n), usage).emit(n)

def unless_method_member():
    n = field("key", "private-identifier")
    used = field("property", "private-identifier")
    return select.ast("class-body").has(
        field("body", "method-definition").has(n),
        contains("member-expression", outside = CLASS_OUTSIDE).has(used),
    ).has(n.text.is_(used.text)).emit(n)

def unless_method_in():
    n = field("key", "private-identifier")
    used = field("left", "private-identifier")
    return select.ast("class-body").has(
        field("body", "method-definition").has(n),
        contains("binary-expression", outside = CLASS_OUTSIDE).has(used),
    ).has(n.text.is_(used.text)).emit(n)

QUERY = query(
    [arm0(), arm1()],
    unless = [
        unless_prop_used(contains("member-expression", outside = CLASS_OUTSIDE).has(field("property", "private-identifier"), ancestor(READ_ANCESTORS, outside = CLASS_OUTSIDE))),
        unless_prop_used(contains("logical-expression", outside = CLASS_OUTSIDE).has(field("left", "member-expression").has(field("property", "private-identifier")))),
        unless_prop_used(contains("conditional-expression", outside = CLASS_OUTSIDE).has(field("test", "member-expression").has(field("property", "private-identifier")))),
        unless_prop_used(contains("member-expression", outside = CLASS_OUTSIDE).has(field("object", "member-expression").has(field("property", "private-identifier")))),
        unless_prop_used(contains("binary-expression", outside = CLASS_OUTSIDE).has(child("member-expression").has(field("property", "private-identifier")))),
        unless_prop_used(contains("assignment-expression", outside = CLASS_OUTSIDE).has(field("right", "member-expression").has(field("property", "private-identifier")))),
        unless_method_member(),
        unless_method_in(),
    ],
    suppress = suppress(["no-unused-private-class-members"]),
)
