load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    k1 = field("keys", ["constant", "unary-op", "bin-op", "tuple", "joined-str"])
    k2 = field("keys", ["constant", "unary-op", "bin-op", "tuple", "joined-str"])
    return select.ast("dict").has(k1, k2).count(field("keys"), gt(1)).has(k1.start.is_(lt(k2.start)), k1.constant_key.is_(k2.constant_key)).emit(k2)

def arm1():
    k1 = field("keys", "tuple")
    k2 = field("keys", "tuple")
    return select.ast("dict").has(k1.no(contains(["lambda", "list", "slice", "joined-str"])), k2.no(contains(["lambda", "list", "slice", "joined-str"]))).no(child("doublestar"), contains(["named-expr", "call", "await", "yield", "yield-from", "generator-exp", "list-comp", "set-comp", "dict-comp", "formatted-value", "template-str", "interpolation", "attribute", "subscript", "bin-op", "unary-op", "compare", "bool-op", "if-exp", "starred", "set", "dict"])).count(field("keys"), gt(1)).has(k1.start.is_(lt(k2.start)), k1.expression_key.is_(k2.expression_key)).emit(k2)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F601"]),
)
