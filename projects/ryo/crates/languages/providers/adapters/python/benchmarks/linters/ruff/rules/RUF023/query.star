load("python/ruff/noqa-directives.star", "suppress")

CLS_ANC = ancestor("class-def", outside = ["function-def", "async-function-def"])

def arm0(branch):
    v = field("value", ["list", "tuple", "set"])
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", start = gt(e1.start))
    base = select.ast("assign").has(
        CLS_ANC,
        field("targets", "name", static_name = "__slots__"),
        v.has(e1.has(child("string-part")), e2.has(child("string-part")).first()).no(
            field("elts", not_("constant")),
            field("elts", "constant").has(child("bytes-part")),
        ),
    ).count(field("targets"), 1).has(e2.field_index.is_(e1.field_index + 1))
    if branch == 0:
        return base.has(natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    else:
        return base.has(natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)

def arm1(branch):
    v = field("value", ["list", "tuple", "set"])
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", start = gt(e1.start))
    base = select.ast("ann-assign").has(
        CLS_ANC,
        field("target", "name", static_name = "__slots__"),
        v.has(e1.has(child("string-part")), e2.has(child("string-part")).first()).no(
            field("elts", not_("constant")),
            field("elts", "constant").has(child("bytes-part")),
        ),
    ).has(e2.field_index.is_(e1.field_index + 1))
    if branch == 0:
        return base.has(natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    else:
        return base.has(natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)

def arm2(branch):
    v = field("value", "dict")
    k1 = field("keys", "constant")
    k2 = field("keys", "constant", start = gt(k1.start))
    base = select.ast("assign").has(
        CLS_ANC,
        field("targets", "name", static_name = "__slots__"),
        v.has(
            k1.has(child("string-part")),
            k2.has(child("string-part")).first(),
        ).no(
            field("keys", not_("constant")),
            field("keys", "constant").has(child("bytes-part")),
            child("doublestar"),
        ),
    ).count(field("targets"), 1).has(k2.field_index.is_(k1.field_index + 1))
    if branch == 0:
        return base.has(natural_key(k1.string_decoded).is_(gt(natural_key(k2.string_decoded)))).emit(v)
    else:
        return base.has(natural_key(k1.string_decoded).is_(natural_key(k2.string_decoded)), k1.string_decoded.is_(gt(k2.string_decoded))).emit(v)

QUERY = query(
    [arm0(b) for b in range(2)] + [arm1(b) for b in range(2)] + [arm2(b) for b in range(2)],
    suppress = suppress(["RUF023"]),
)
