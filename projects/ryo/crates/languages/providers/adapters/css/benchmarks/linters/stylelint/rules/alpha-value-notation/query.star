load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = ancestor("declaration")
    return select.ast("percentage-token").has(d).has(d.static_name.matches(r"(?i)^(?:opacity|fill-opacity|flood-opacity|stop-opacity|stroke-opacity)$"))

def arm1():
    d = ancestor("declaration")
    return select.ast("number-token").has(d).has(d.static_name.matches(r"(?i)^shape-image-threshold$"))

def arm2():
    f = parent("function")
    return select.ast("number-token").has(f.has(ancestor("declaration")), prior("delim-token", text = "/")).has(f.static_name.matches(r"(?i)^(?:color|hsl|hsla|rgb|rgba|hwb|lab|lch|oklab|oklch)$"))

def arm3():
    f = select.ast("function")
    n = child("number-token").has(prior("comma-token")).no(before("comma-token"))
    return f.has(
        f.static_name.matches(r"(?i)^(?:rgb|rgba|hsl|hsla)$"),
        ancestor("declaration"),
        n,
    ).count(child("comma-token"), 3).emit(n)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["alpha-value-notation"]),
)
