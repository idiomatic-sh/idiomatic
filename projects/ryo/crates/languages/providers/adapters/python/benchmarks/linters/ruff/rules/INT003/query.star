load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", "name")
    return select.ast("bin-op", tag = "percent").has(field("left", "constant").has(child("string-part")), parent("call-arguments").has(parent("call").has(f))).no(after()).has(f.static_name.is_(["_", "gettext", "ngettext"]))

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("bin-op", tag = "percent").has(field("left", "constant").has(child("string-part")), parent("call-arguments").has(parent("call").has(f))).no(after()).has(f.qualified_name.is_(["gettext.gettext", "gettext.ngettext", "builtins._", "builtins.gettext", "builtins.ngettext"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["INT003"]),
)
