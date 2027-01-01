DIRECTIVE = r"^\s*shellcheck\s+(?:[^\s#]+\s+)*(?P<next>disable=)(?P<list>[A-Za-z0-9,_-]+)(?:\s+.*)?$"
ENTRY = r"(?:^|,)\s*(?P<name>[A-Za-z0-9_-]+)\s*"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
