def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "swagger"), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(child("object").has(child("member", static_name = "in").has(k, field("value", "string", static_name = "formData")))))).no(child("member", static_name = "consumes").has(field("value", "array").has(child("string", static_name = ["application/x-www-form-urlencoded", "multipart/form-data"]))))))))))).emit(k)

QUERY = query(arm0())
