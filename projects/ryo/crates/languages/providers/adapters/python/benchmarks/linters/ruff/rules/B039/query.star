load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = select.ast("keyword")
    f = field("func", ["name", "attribute"])
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp", "call"])
    return kw.has(parent("call-arguments").has(parent("call").has(f)), field("arg", "identifier"), v.first()).has(f.qualified_name.is_("contextvars.ContextVar"), kw.static_name.is_("default")).emit(v)

def arm1():
    kw = select.ast("keyword")
    f = field("value", ["name", "attribute"])
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp", "call"])
    return kw.has(parent("call-arguments").has(parent("call").has(field("func", "subscript").has(f.first()))), field("arg", "identifier"), v.first()).has(f.qualified_name.is_("contextvars.ContextVar"), kw.static_name.is_("default")).emit(v)

def arm2():
    cf = field("func", ["name", "attribute"])
    kw = parent("keyword")
    return select.ast("call").has(cf, kw.has(field("arg", "identifier"))).has(kw.static_name.is_("default"), cf.qualified_name.is_(["datetime.date", "datetime.datetime", "datetime.time", "datetime.timedelta", "datetime.timezone", "datetime.tzinfo", "decimal.Decimal", "fractions.Fraction", "operator.attrgetter", "operator.itemgetter", "operator.methodcaller", "pathlib.Path", "types.MappingProxyType", "re.compile", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.frozenset", "builtins.int", "builtins.range", "builtins.str", "builtins.tuple", "builtins.slice"]))

def arm3():
    cf = field("value", ["name", "attribute"])
    kw = parent("keyword")
    return select.ast("call").has(field("func", "subscript").has(cf.first()), kw.has(field("arg", "identifier"))).has(kw.static_name.is_("default"), cf.qualified_name.is_(["datetime.date", "datetime.datetime", "datetime.time", "datetime.timedelta", "datetime.timezone", "datetime.tzinfo", "decimal.Decimal", "fractions.Fraction", "operator.attrgetter", "operator.itemgetter", "operator.methodcaller", "pathlib.Path", "types.MappingProxyType", "re.compile", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.frozenset", "builtins.int", "builtins.range", "builtins.str", "builtins.tuple", "builtins.slice"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["B039"]),
)
