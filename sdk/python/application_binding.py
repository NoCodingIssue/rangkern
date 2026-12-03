"""Typed generated records for reviewed, test-only application handlers."""

from application_transport import InvalidArguments, _decode


class Binding:
    def __init__(self, raw, *, binding, capability, behavior):
        if not 1 <= len(raw) <= 4096:
            raise ValueError("binding size")
        record = _decode(raw, allow_arrays=True)
        if (type(record) is not dict or set(record) != {"binding_version", "binding", "capability",
                                                        "behavior", "input", "output"}
                or type(record["binding_version"]) is not int or record["binding_version"] != 1
                or (record["binding"], record["capability"], record["behavior"]) != (binding, capability, behavior)):
            raise ValueError("binding identity")
        self._input = _fields(record["input"])
        self._output = _fields(record["output"])

    def invoke(self, handler, arguments):
        if not _matches(self._input, arguments):
            raise InvalidArguments()
        result = handler(arguments)
        if not _matches(self._output, result):
            raise RuntimeError("invalid operation result")
        return result


def _fields(fields):
    if type(fields) is not list or len(fields) > 16:
        raise ValueError("fields")
    result = {}
    for field in fields:
        if (type(field) is not dict or set(field) != {"name", "required", "shape"}
                or field["required"] is not True or type(field["name"]) is not str
                or not field["name"].isascii() or not field["name"].isidentifier() or field["name"] in result):
            raise ValueError("field")
        shape = field["shape"]
        if shape == {"type": "boolean"}:
            result[field["name"]] = None
        elif (type(shape) is dict and set(shape) == {"type", "min", "max"}
              and shape["type"] == "integer" and all(type(shape[k]) is int for k in ("min", "max"))
              and -(2 ** 31) <= shape["min"] <= shape["max"] < 2 ** 31):
            result[field["name"]] = (shape["min"], shape["max"])
        else:
            raise ValueError("unsupported shape")
    return result


def _matches(fields, values):
    if type(values) is not dict or fields.keys() != values.keys():
        return False
    for key, interval in fields.items():
        value = values[key]
        if interval is None:
            if type(value) is not bool:
                return False
        elif type(value) is not int or not interval[0] <= value <= interval[1]:
            return False
    return True
