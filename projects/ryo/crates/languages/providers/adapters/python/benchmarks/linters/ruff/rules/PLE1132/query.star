load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    k = field("keys", "constant")
    return select.ast("call").has(
        child("call-arguments").has(
            child("keyword").has(child("doublestar", text = "**").first(), field("value", "dict").has(k.has(child("string-part"))).first()).no(field("arg", "identifier")),
            child("keyword", static_name = k.string_decoded).has(field("arg", "identifier")).first(),
        ),
    ).emit(k)

def arm2():
    kw1 = child("keyword")
    k = field("keys", "constant")
    return select.ast("call").has(
        child("call-arguments").has(
            kw1.has(child("doublestar", text = "**").first(), field("value", "dict").has(k.has(child("string-part"))).first()).no(field("arg", "identifier")),
            child("keyword", start = lt(kw1.start)).has(field("value", "dict").has(field("keys", "constant", string_decoded = k.string_decoded).has(child("string-part"))).first()).no(field("arg", "identifier")).first(),
        ),
    ).emit(k)

def arm3():
    k2 = field("keys", "constant")
    k1 = field("keys", "constant", string_decoded = k2.string_decoded, start = lt(k2.start))
    return select.ast("keyword").has(
        parent("call-arguments").has(parent("call")),
        child("doublestar", text = "**").first(),
        field("value", "dict").has(k2.has(child("string-part")), k1.has(child("string-part")).first()),
    ).no(field("arg", "identifier")).emit(k2)

QUERY = query(
    [arm0(), arm2(), arm3()],
    suppress = suppress(["PLE1132"]),
)
