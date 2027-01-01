load("python/ruff/noqa-directives.star", "suppress")

TYPING_GENERICS = [
    "typing.Dict",
    "typing.FrozenSet",
    "typing.List",
    "typing.Optional",
    "typing.Set",
    "typing.Tuple",
    "typing.Type",
    "typing.Union",
]
NOT_PYI = not_(r"\.pyi$")

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    ).first()

def base_sub(check_str_slice):
    r = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = TYPING_GENERICS)
    sub = parent("subscript").has(
        field("value", ["name", "attribute"], start = r.start).first(),
    ).no(
        field("slice", "starred"),
        field("slice", "tuple").has(contains("starred")),
        ancestor("module").has(future_ann()),
    )
    if check_str_slice:
        sub = sub.no(field("slice", "constant").has(child("string-part")))
    return r, sub

def arm0():
    r, sub = base_sub(True)
    ret = field("returns")
    return r.has(sub.has(ancestor(["function-def", "async-function-def"]).has(ret))).has(sub.start.is_(ge(ret.start)), sub.end.is_(le(ret.end)))

def arm1():
    r, sub = base_sub(True)
    ann = field("annotation")
    return r.has(sub.has(ancestor("arg").has(ann))).has(sub.start.is_(ge(ann.start)), sub.end.is_(le(ann.end)))

def arm2():
    r, sub = base_sub(False)
    ann = field("annotation")
    return r.has(sub.has(parent("ann-assign").has(ancestor(["function-def", "async-function-def"]), ann))).has(sub.start.is_(ann.start), sub.end.is_(ann.end))

def arm3():
    r, sub = base_sub(True)
    ann = field("annotation")
    return r.has(sub.has(ancestor("ann-assign").has(ann))).has(sub.start.is_(ge(ann.start)), sub.end.is_(le(ann.end)))

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["FA100"]),
)
