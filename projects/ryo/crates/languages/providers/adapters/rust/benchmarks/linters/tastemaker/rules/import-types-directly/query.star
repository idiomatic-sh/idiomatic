QUERY = query(
    [
        select.glob(["src/**", "**/src/**"]).ast("path").has(field("segment", "path-segment").has(field("name-ref", "name-ref").has(child("ident", matches = r"^[A-Z][a-zA-Z0-9]*[a-z][a-zA-Z0-9]*$", text = not_("Self")))), field("qualifier", "path").has(field("segment", "path-segment").has(child("name-ref").has(child(["ident", "crate-kw", "self-kw", "super-kw"], matches = r"^(?:r#)?[a-z_][a-zA-Z_0-9]*$"))))).no(ancestor("use"), ancestor("item-list")),
        select.glob(["src/**", "**/src/**"]).ast("path").has(field("segment", "path-segment").has(field("name-ref", "name-ref").has(child("ident", matches = r"^[A-Z][a-zA-Z0-9]*[a-z][a-zA-Z0-9]*$", text = not_("Self")))), field("qualifier", "path").has(field("segment", "path-segment").has(child("name-ref").has(child(["ident", "crate-kw", "self-kw"], matches = r"^(?:r#)?[a-z_][a-zA-Z_0-9]*$")))), ancestor("item-list")).no(ancestor("use")),
        select.glob(["src/**", "**/src/**"]).ast("path").has(parent("path-type"), field("segment", "path-segment").has(field("name-ref", "name-ref").has(child("ident", matches = r"^[A-Z][A-Z0-9_]*$"))), field("qualifier", "path").has(field("segment", "path-segment").has(child("name-ref").has(child(["ident", "crate-kw", "self-kw", "super-kw"], matches = r"^(?:r#)?[a-z_][a-zA-Z_0-9]*$"))))).no(ancestor("use")),
    ],
)
