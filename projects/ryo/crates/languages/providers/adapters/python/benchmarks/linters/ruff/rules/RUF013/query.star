load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = field("annotation", ["name", "attribute"])
    return select.ast("parameter-with-default").has(def_val.last(), p.has(ann).first()).has(p.end.is_(lt(def_val.start)), ann.qualified_name.matches(r"^(?:builtins|typing|typing_extensions|collections|pathlib|datetime|re|os|sys|io|decimal|fractions|uuid|enum|functools|itertools|json|logging|math|random|socket|subprocess|threading|time|types|urllib)[.]"), ann.qualified_name.is_(not_(["typing.Optional", "typing_extensions.Optional", "typing.Any", "typing_extensions.Any", "builtins.object", "typing.Hashable", "typing_extensions.Hashable", "collections.abc.Hashable"]))).emit(ann)

def arm1():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = field("annotation", "subscript")
    base = field("value", ["name", "attribute"])
    return select.ast("parameter-with-default").has(def_val.last(), p.has(ann.has(base.first()).no(contains("constant", text = "None"))).first()).has(p.end.is_(lt(def_val.start)), base.qualified_name.matches(r"^(?:builtins|typing|typing_extensions|collections|pathlib|datetime|re|os|sys|io|decimal|fractions|uuid|enum|functools|itertools|json|logging|math|random|socket|subprocess|threading|time|types|urllib)[.]"), base.qualified_name.is_(not_(["typing.Optional", "typing_extensions.Optional", "typing.Annotated", "typing_extensions.Annotated"]))).emit(ann)

def arm2():
    def_val = child("constant", text = "None")
    p = child("arg")
    base = field("value", ["name", "attribute"])
    ann = field("elts", ["name", "attribute"])
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "subscript").has(base.first(), field("slice", "tuple").has(ann))).first()).has(p.end.is_(lt(def_val.start)), base.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), ann.field_index.is_(0), ann.qualified_name.matches(r"^(?:builtins|typing|typing_extensions|collections|pathlib|datetime|re|os|sys|io|decimal|fractions|uuid|enum|functools|itertools|json|logging|math|random|socket|subprocess|threading|time|types|urllib)[.]"), ann.qualified_name.is_(not_(["typing.Optional", "typing_extensions.Optional", "typing.Any", "typing_extensions.Any", "builtins.object", "typing.Hashable", "typing_extensions.Hashable", "collections.abc.Hashable"]))).emit(ann)

def arm3():
    def_val = child("constant", text = "None")
    p = child("arg")
    base = field("value", ["name", "attribute"])
    base2 = field("value", ["name", "attribute"])
    ann = field("elts", "bin-op")
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "subscript").has(base.first(), field("slice", "tuple").has(field("elts", "subscript").has(base2.first(), field("slice", "tuple").has(ann))))).first()).has(p.end.is_(lt(def_val.start)), base.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), base2.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), ann.field_index.is_(0), ann.op.is_("|")).emit(ann)

def arm4():
    def_val = child("constant", text = "None")
    p = child("arg")
    base = field("value", ["name", "attribute"])
    ann = field("elts", "bin-op")
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "subscript").has(base.first(), field("slice", "tuple").has(ann))).first()).has(p.end.is_(lt(def_val.start)), base.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), ann.field_index.is_(0), ann.op.is_("|")).emit(ann)

def arm5():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = field("annotation", "bin-op")
    return select.ast("parameter-with-default").has(def_val.last(), p.has(ann.no(contains("constant", text = "None"))).first()).has(p.end.is_(lt(def_val.start)), ann.op.is_("|")).emit(ann)

def arm6():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = child(["name", "attribute"])
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "constant").has(ann)).first()).has(p.end.is_(lt(def_val.start)), ann.qualified_name.matches(r"^(?:builtins|typing|typing_extensions|collections|pathlib|datetime|re|os|sys|io|decimal|fractions|uuid|enum|functools|itertools|json|logging|math|random|socket|subprocess|threading|time|types|urllib)[.]"), ann.qualified_name.is_(not_(["typing.Optional", "typing_extensions.Optional", "typing.Any", "typing_extensions.Any", "builtins.object", "typing.Hashable", "typing_extensions.Hashable", "collections.abc.Hashable"]))).emit(ann)

def arm7():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = child("subscript")
    base = field("value", ["name", "attribute"])
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "constant").has(ann.has(base.first()).no(contains("constant", text = "None")))).first()).has(p.end.is_(lt(def_val.start)), base.qualified_name.matches(r"^(?:builtins|typing|typing_extensions|collections|pathlib|datetime|re|os|sys|io|decimal|fractions|uuid|enum|functools|itertools|json|logging|math|random|socket|subprocess|threading|time|types|urllib)[.]"), base.qualified_name.is_(not_(["typing.Optional", "typing_extensions.Optional", "typing.Annotated", "typing_extensions.Annotated"]))).emit(ann)

def arm8():
    def_val = child("constant", text = "None")
    p = child("arg")
    ann = child("bin-op")
    return select.ast("parameter-with-default").has(def_val.last(), p.has(field("annotation", "constant").has(ann.no(contains("constant", text = "None")))).first()).has(p.end.is_(lt(def_val.start)), ann.op.is_("|")).emit(ann)

def arm9(branch):
    s = contains("constant")
    base = select.ast(["subscript", "bin-op"]).has(s.has(child(["string-part", "bytes-part"])))
    if branch == 0:
        return base.has(s.string_decoded.is_("None"))
    else:
        return base.has(s.string_decoded.matches(not_(r"^[ \t]*[a-zA-Z_]")))

def arm10():
    uv = field("value", ["name", "attribute"])
    t = field("elts", "name")
    return select.ast("subscript").has(uv.first(), field("slice", "tuple").has(t)).has(uv.qualified_name.is_(["typing.Union", "typing_extensions.Union"]), t.binding_kind.is_(["variable", "type-alias"]))

def arm11():
    t = contains("name")
    return select.ast("bin-op", op = "|").has(t).has(t.binding_kind.is_(["variable", "type-alias"]))

def arm12():
    n = contains(["name", "attribute"])
    return select.ast(["subscript", "bin-op"]).has(n).has(n.qualified_name.is_(["typing.Optional", "typing_extensions.Optional", "typing.Any", "typing_extensions.Any", "builtins.object", "typing.Hashable", "typing_extensions.Hashable", "collections.abc.Hashable"]))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
    ],
    unless = [select.ast(["subscript", "bin-op"]).has(contains("constant", text = "None"))] + [arm9(branch) for branch in range(2)] + [arm10(), arm11(), arm12()],
    suppress = suppress(["RUF013"]),
)
