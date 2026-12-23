"""Values of the engine's components, by the JSON schemas its `types` command gives. Without bpy."""

import difflib

# What a glTF node says by itself. Set twice, one of them would be ignored.
OF_THE_NODE = ("Name", "Transform")


def form(schema):
    """What a value looks like, one of the rows a schema of crates/engine/src/schema.rs can be."""
    if "oneOf" in schema:
        return "choice"
    if "anyOf" in schema:
        return "optional"
    if "properties" in schema:
        return "struct"
    items = schema.get("prefixItems", [])
    if 2 <= len(items) <= 32 and all(item.get("type") == "number" for item in items):
        return "vector"
    if schema.get("type") in ("number", "integer", "boolean", "string"):
        return schema["type"]
    # Lists, maps and what writes itself.
    return "json"


def variants(schema):
    """The choices of an enum by name, each with the schema of what it holds, or None."""
    return {
        of["const"] if "const" in of else of["required"][0]: None if "const" in of else of["properties"][of["required"][0]]
        for of in schema["oneOf"]
    }


def blank(schema):
    """A value to start from. Numbers are 1, as a size of 0 is refused."""
    match form(schema):
        case "choice":
            name, held = next(iter(variants(schema).items()))
            return name if held is None else {name: blank(held)}
        case "optional":
            return None
        case "struct":
            return {name: blank(of) for name, of in schema["properties"].items()}
        case "vector":
            return [1.0] * len(schema["prefixItems"])
        case "json":
            return {} if schema.get("type") == "object" else []
        case simple:
            return {"number": 1.0, "integer": 0, "boolean": False, "string": ""}[simple]


def misfit(schema, value, where="it"):
    """Why the engine would refuse a value, or None. What a struct leaves out, the engine fills in."""
    match form(schema):
        case "choice":
            choices = variants(schema)
            name = next(iter(value)) if isinstance(value, dict) and len(value) == 1 else value
            if not isinstance(name, str) or name not in choices:
                return f"{where} must be one of {', '.join(choices)}"
            if isinstance(value, dict) != (choices[name] is not None):
                return f"{where}: {name} holds {'nothing' if choices[name] is None else 'a value'}"
            return choices[name] and misfit(choices[name], value[name], f"{where}.{name}")
        case "optional":
            return None if value is None else misfit(schema["anyOf"][1], value, where)
        case "struct":
            if not isinstance(value, dict):
                return f"{where} must be an object"
            for name, held in value.items():
                if name not in schema["properties"]:
                    return f"{where} has no {name!r}, only {', '.join(schema['properties'])}"
                if trouble := misfit(schema["properties"][name], held, f"{where}.{name}"):
                    return trouble
            return None
        case "vector":
            count = len(schema["prefixItems"])
            right = isinstance(value, list) and len(value) == count and all(map(is_number, value))
            return None if right else f"{where} must be {count} numbers"
        case "json":
            return None
        case simple:
            right = {
                "number": is_number(value),
                "integer": is_number(value) and int(value) == value,
                "boolean": isinstance(value, bool),
                "string": isinstance(value, str),
            }[simple]
            return None if right else f"{where} must be a {simple}"


def is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def troubles(types, components):
    """What the engine would say to the components of one object."""
    for name, value in components.items():
        if name in OF_THE_NODE:
            yield f"{name} comes from the object itself"
        elif name not in types:
            close = difflib.get_close_matches(name, types, 3)
            yield f"the engine has no component {name!r}; close to it: {', '.join(close) or 'nothing'}"
        elif trouble := misfit(types[name]["schema"], value, name):
            yield trouble


def dig(value, path):
    """The part of a value at a path of names, or KeyError."""
    for name in path:
        if not isinstance(value, dict):
            raise KeyError(name)
        value = value[name]
    return value


def put(value, path, new):
    """The value with the part at the path replaced."""
    if not path:
        return new
    value = dict(value) if isinstance(value, dict) else {}
    value[path[0]] = put(value.get(path[0]), path[1:], new)
    return value
