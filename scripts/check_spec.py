"""Fails when an operation or query parameter in the OpenAPI spec has no
client method.

Usage: check_spec.py <openapi.yaml> <client.rs>
"""

import re
import sys

METHODS = {"get", "post", "put", "patch", "delete"}


def normalize(path):
    return re.sub(r"\{[^}]*\}", "{}", path.split("?", 1)[0])


def spec_operations(text):
    """Each operation's query parameter names."""
    operations = {}
    path = operation = None
    in_query = False
    for line in text.splitlines():
        if match := re.fullmatch(r"  (/\S*):", line):
            path, operation = normalize(match.group(1)), None
        elif path and (match := re.fullmatch(r"    (\w+):", line)):
            operation = None
            if match.group(1) in METHODS:
                operation = (match.group(1).upper(), path)
                operations[operation] = set()
        elif operation and re.fullmatch(r"      - in: \w+", line):
            in_query = line.endswith("query")
        elif operation and in_query and (match := re.fullmatch(r"        name: (\w+)", line)):
            operations[operation].add(match.group(1))
        elif line and not line.startswith(" "):
            path = operation = None
    return operations


def client_operations(text):
    """Each operation's query parameter names, merged across methods."""
    operations = {}
    for chunk in re.split(r"\bfn \w+", text):
        methods = set(re.findall(r"Method::([A-Z]+)", chunk))
        literals = re.findall(r'"(/[a-z][^"]*)"', chunk)
        params = set(re.findall(r'\bpush\("(\w+)"', chunk))
        params |= {p for literal in literals for p in re.findall(r"[?&](\w+)=", literal)}
        if "push_page(" in chunk:
            params |= {"last_cursor", "limit"}
        if "push_market(" in chunk:
            params |= {"venue_id", "asset_id"}
        for method in methods:
            for literal in literals:
                operations.setdefault((method, normalize(literal)), set()).update(params)
    return operations


def main():
    spec_path, client_path = sys.argv[1:3]
    with open(spec_path) as f:
        spec = spec_operations(f.read())
    with open(client_path) as f:
        client = client_operations(f.read())

    if not spec:
        sys.exit("no operations found in the spec")

    missing = []
    for method, path in sorted(spec, key=lambda op: (op[1], op[0])):
        if (method, path) not in client:
            missing.append(f"{method} {path}")
        for param in sorted(spec[method, path] - client.get((method, path), set())):
            missing.append(f"{method} {path} ?{param}")

    for line in missing:
        print(f"missing: {line}")

    print(f"{len(spec)} spec operations, {len(missing)} gaps")
    sys.exit(1 if missing else 0)


if __name__ == "__main__":
    main()
