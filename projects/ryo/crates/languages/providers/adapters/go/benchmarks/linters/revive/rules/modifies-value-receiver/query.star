load("go/revive/revive-directives.star", "suppress")

def arm0():
    recv = child("parameter-declaration")
    assign = contains("assignment-statement")
    decl = declaration("parameter-declaration")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(recv.has(field("name", "identifier"), field("type", ["type-identifier", "generic-type"])).first()), field("body", "block").has(assign.has(field("left", "expression-list").has(child("identifier").has(decl))))).has(decl.start.is_(recv.start)).emit(assign)

def arm1():
    recv = child("parameter-declaration")
    assign = contains("assignment-statement")
    decl = declaration("parameter-declaration")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(recv.has(field("name", "identifier"), field("type", ["type-identifier", "generic-type"])).first()), field("body", "block").has(assign.has(field("left", "expression-list").has(child("selector-expression").has(field("operand", "identifier", through = [("selector-expression", "operand"), ("index-expression", "operand"), ("slice-expression", "operand"), ("type-assertion-expression", "operand"), ("call-expression", "function"), "parenthesized-expression"]).has(decl)))))).has(decl.start.is_(recv.start)).emit(assign)

def arm2():
    recv = child("parameter-declaration")
    stmt = contains(["inc-statement", "dec-statement"])
    decl = declaration("parameter-declaration")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(recv.has(field("name", "identifier"), field("type", ["type-identifier", "generic-type"])).first()), field("body", "block").has(stmt.has(child("identifier").has(decl)))).has(decl.start.is_(recv.start)).emit(stmt)

def arm3():
    recv = child("parameter-declaration")
    stmt = contains(["inc-statement", "dec-statement"])
    decl = declaration("parameter-declaration")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(recv.has(field("name", "identifier"), field("type", ["type-identifier", "generic-type"])).first()), field("body", "block").has(stmt.has(child("selector-expression").has(field("operand", "identifier", through = [("selector-expression", "operand"), ("index-expression", "operand"), ("slice-expression", "operand"), ("type-assertion-expression", "operand"), ("call-expression", "function"), "parenthesized-expression"]).has(decl))))).has(decl.start.is_(recv.start)).emit(stmt)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["modifies-value-receiver"]),
)
