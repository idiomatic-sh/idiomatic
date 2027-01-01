load("python/ruff/noqa-directives.star", "suppress")

UNION_NAMES = ["typing.Union", "typing_extensions.Union", "_typeshed.Union"]
NON_PIPE_OPS = ["+", "-", "*", "/", "//", "%", "**", "<<", ">>", "&", "^", "@"]
COMPOUND = ["tuple", "bin-op", "subscript"]

def isinstance_with_arg2(arg2, no_kw = False):
    checked = arg2.no(after("keyword"), before()).count(after(), 1) if no_kw else arg2.no(before()).count(after(), 1)
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.isinstance"),
        child("call-arguments").has(checked),
    )

def type_call(extra = None):
    base = child("call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"))
    return base if extra == None else base.has(extra)

QUERY = query(
    [
        isinstance_with_arg2(child("tuple"), no_kw = True),
        isinstance_with_arg2(child("bin-op", op = "|"), no_kw = True),
        isinstance_with_arg2(child("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_NAMES)), no_kw = True),
        isinstance_with_arg2(type_call(), no_kw = True),
    ],
    unless = [
        isinstance_with_arg2(child("tuple").count(field("elts"), 0)),
        isinstance_with_arg2(child(COMPOUND).has(contains("tuple", outside = "call").count(field("elts"), 0))),
        isinstance_with_arg2(child("bin-op").has(field("left", "constant", text = "None"), field("right", "constant", text = "None"))),
        isinstance_with_arg2(child(COMPOUND).has(contains("bin-op", outside = "call").has(field("left", "constant", text = "None"), field("right", "constant", text = "None")))),
        isinstance_with_arg2(child("bin-op", op = NON_PIPE_OPS)),
        isinstance_with_arg2(child(COMPOUND).has(contains("bin-op", outside = "call", op = NON_PIPE_OPS))),
        isinstance_with_arg2(child("subscript").has(field("value", not_(["name", "attribute"])))),
        isinstance_with_arg2(child(COMPOUND).has(contains("subscript", outside = "call").has(field("value", not_(["name", "attribute"]))))),
        isinstance_with_arg2(child("subscript").has(field("value", ["name", "attribute"], qualified_name = not_(UNION_NAMES)))),
        isinstance_with_arg2(child(COMPOUND).has(contains("subscript", outside = "call").has(field("value", ["name", "attribute"], qualified_name = not_(UNION_NAMES))))),
        isinstance_with_arg2(child("subscript").has(field("slice", ["name", "attribute"]))),
        isinstance_with_arg2(child(COMPOUND).has(contains("subscript", outside = "call").has(field("slice", ["name", "attribute"])))),
        isinstance_with_arg2(child(COMPOUND).has(contains(not_(["call", "tuple", "bin-op", "subscript", "constant", "name", "attribute"]), outside = "call"))),
        isinstance_with_arg2(child(COMPOUND).has(contains("constant", outside = "call", text = not_("None")))),
        isinstance_with_arg2(child(COMPOUND).has(contains("constant", outside = "call", text = "None").has(parent("tuple").no(parent("subscript"))))),
        isinstance_with_arg2(child(COMPOUND).has(contains(["name", "attribute"], outside = "call").no(parent("call"), parent("subscript"), parent("attribute")))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", not_(["name", "attribute"]))))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = not_("builtins.type"))))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments", text = "()")))),
        isinstance_with_arg2(child("call").has(field("func", not_(["name", "attribute"])))),
        isinstance_with_arg2(child("call").has(field("func", ["name", "attribute"], qualified_name = not_("builtins.type")))),
        isinstance_with_arg2(type_call(child("call-arguments", text = "()"))),
        isinstance_with_arg2(type_call(child("call-arguments").count(child(), gt(1)))),
        isinstance_with_arg2(type_call(child("call-arguments").has(child(not_("constant"))))),
        isinstance_with_arg2(type_call(child("call-arguments").has(child("constant", text = not_("None"))))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").count(child(), gt(1))))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child(not_("constant")))))),
        isinstance_with_arg2(child(COMPOUND).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = "builtins.type"), child("call-arguments").has(child("constant", text = not_("None")))))),
    ],
    suppress = suppress(["FURB168"]),
)
