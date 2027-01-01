load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    sa = field("func", "attribute")
    v = field("value", ["name", "attribute"])
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.map"),
        child("call-arguments").count(child(), 2).has(
            child(["name", "attribute"], qualified_name = "builtins.int").no(after()).first(),
            child("call").no(before()).has(
                sa.has(v.first()),
                child("call-arguments").count(child(), 1).has(
                    child("constant", string_decoded = ".").has(child("string-part")).first(),
                ).first(),
            ).first(),
        ).first(),
    ).has(sa.static_name.is_("split"), v.static_name.is_("__version__"))

def arm1():
    sa = field("func", "attribute")
    v = field("value", ["name", "attribute"])
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.map"),
        child("call-arguments").count(child(), 2).has(
            child(["name", "attribute"], qualified_name = "builtins.int").no(after()).first(),
            child("call").no(before()).has(
                sa.has(v.first()),
                child("call-arguments").count(child(), 1).has(
                    child("keyword").has(
                        field("arg", "identifier", text = "sep"),
                        field("value", "constant", string_decoded = ".").has(child("string-part")).first(),
                    ).first(),
                ).first(),
            ).first(),
        ).first(),
    ).has(sa.static_name.is_("split"), v.static_name.is_("__version__"))

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["RUF048"]),
)
