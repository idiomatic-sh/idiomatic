load("python/ruff/noqa-directives.star", "suppress")

DICT_QNS = ["builtins.dict", "typing.Dict"]

def zip_arm(decl_branch):
    a1 = child("call")
    d1 = field("value", "name")
    a2 = child("call")
    d2 = field("value", "name")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.zip"),
        child("call-arguments").has(
            a1.has(field("func", "attribute").has(d1.has(decl_branch), field("attr", "identifier", text = "keys"))).no(child("call-arguments").has(child())).first(),
            a2.has(field("func", "attribute").has(d2, field("attr", "identifier", text = "values"))).no(child("call-arguments").has(child()), before(not_("keyword"))).last(),
        ).no(
            child("starred"),
            child("keyword").has(field("arg", "identifier", text = not_("strict"))),
            child("keyword").no(field("arg")),
        ).first(),
    ).has(a1.field_index.is_(0), a2.field_index.is_(1), d1.binding_id.is_(d2.binding_id))

QUERY = query(
    [
        zip_arm(declaration("name").has(parent("assign").has(field("value", ["dict", "dict-comp"])))),
        zip_arm(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.dict"))))),
        zip_arm(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = DICT_QNS)))),
        zip_arm(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = DICT_QNS))))),
        zip_arm(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = DICT_QNS))),
        zip_arm(declaration("arg").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = DICT_QNS)))),
    ],
    suppress = suppress(["SIM911"]),
)
