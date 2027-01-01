def arm0():
    bang = child("bang")
    id = child("ident", text = ["assert_matches", "debug_assert_matches", "format", "format_args", "eprint", "eprintln", "print", "println", "write", "writeln", "matches"])
    return select.ast("macro-call").has(bang.first(), field("path", "path").has(child("path-segment").has(child("name-ref").has(id.first()).first())), child("token-tree").has(child(["l-brack", "l-curly"]))).no(child("comment")).has(id.end.is_(bang.start))

def arm1():
    tree = select.ast("token-tree", starts_with = not_("("))
    id = prior("ident", text = ["assert_matches", "debug_assert_matches", "format", "format_args", "eprint", "eprintln", "print", "println", "write", "writeln", "matches"])
    return tree.has(child(["l-brack", "l-curly"]), prior("bang").has(id), ancestor(["macro-rules", "macro-def"])).emit(id).span(id, tree)

def arm2():
    bang = child("bang")
    id = child("name-ref", text = "vec")
    return select.ast("macro-call").has(bang.first(), field("path", "path").has(child("path-segment").has(id.first())), child("token-tree").has(child(["l-paren", "l-curly"]))).no(child("comment")).has(id.end.is_(bang.start))

def arm3():
    tree = select.ast("token-tree", starts_with = not_("["))
    id = prior("ident", text = "vec")
    return tree.has(child(["l-paren", "l-curly"]), prior("bang").has(id), ancestor(["macro-rules", "macro-def"])).emit(id).span(id, tree)

def arm4():
    bang = child("bang")
    id = child("name-ref", text = "cfg_select")
    return select.ast("macro-call").has(bang.first(), field("path", "path").has(child("path-segment").has(id.first())), child("token-tree").has(child(["l-brack", "l-paren"]))).no(child("comment")).has(id.end.is_(bang.start))

def arm5():
    tree = select.ast("token-tree", starts_with = not_("{"))
    id = prior("ident", text = "cfg_select")
    return tree.has(child(["l-brack", "l-paren"]), prior("bang").has(id), ancestor(["macro-rules", "macro-def"])).emit(id).span(id, tree)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress_scoped("clippy::nonstandard_macro_braces,clippy::style,clippy::all"),
)
