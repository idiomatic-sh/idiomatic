load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = parent("function")
    return select.ast("number-token").has(f.has(ancestor("declaration")), prior("function-token")).has(f.static_name.matches(r"(?i)^(?:lab|lch|oklab|oklch)$"))

def arm1():
    f = parent("function")
    kw = prior("ident-token")
    return select.ast("number-token").has(f.has(ancestor("declaration")), prior(["ident-token", "hash-token"]).has(kw.has(prior("function-token")))).has(f.static_name.matches(r"(?i)^(?:lab|lch|oklab|oklch)$"), kw.static_name.matches(r"(?i)^from$"))

def arm2():
    f = select.ast("function")
    kw = child("ident-token")
    kw2 = prior("ident-token")
    n = child("number-token").has(prior("function"))
    return f.has(
        f.static_name.matches(r"(?i)^(?:lab|lch|oklab|oklch)$"),
        ancestor("declaration"),
        kw.has(kw.static_name.matches(r"(?i)^from$"), prior("function-token")).first(),
        child("function").has(kw2.has(kw2.static_name.matches(r"(?i)^from$"))),
        n,
    ).emit(n)

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["lightness-notation"]),
)
