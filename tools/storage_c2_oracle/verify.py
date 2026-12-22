"""Whole-body verification for synthetic C2 HTTP fixtures."""
from .temporal import validate_temporal
from .errors import OracleError
from .compare import scalar
from .projection import projection_interval
from .reference import series, amounts, rounded, period
from urllib.parse import urlparse, parse_qs


def configuration(config):
    if set(config) != {"fixture_kind", "timezone", "currency", "meters"} or config["fixture_kind"] != "synthetic-c2-v1":
        raise OracleError("only the explicit synthetic C2 fixture configuration is supported")
    if type(config["timezone"]) is not str or type(config["currency"]) is not str or not isinstance(config["meters"], list):
        raise OracleError("expected timezone/currency strings and a meter array")
    ids = []
    for meter in config["meters"]:
        if set(meter) != {"id", "name", "point", "role"} or meter["role"] not in ["grid", "total", "circuit", "appliance"] or not all(type(value) is str for value in meter.values()):
            raise OracleError("unsupported synthetic meter metadata")
        ids.append(meter["id"])
    if len(ids) != len(set(ids)):
        raise OracleError("duplicate expected meter")


def compare(expected, actual, path=(), energy=False):
    if isinstance(expected, dict):
        if not isinstance(actual, dict) or expected.keys() != actual.keys():
            raise OracleError(f"{path}: object fields differ")
        for key in expected:
            compare(expected[key], actual[key], path + (key,), energy)
    elif isinstance(expected, list):
        if not isinstance(actual, list) or len(expected) != len(actual):
            raise OracleError(f"{path}: array length differs")
        for index, value in enumerate(expected):
            compare(value, actual[index], path + (index,), energy)
    else:
        field = path[-1] if path else None
        # Raw/edge Values remain strictly typed. Only AVG has a tolerance;
        # f64 DTO fields accept JSON integer notation with exact numeric value.
        role = "average" if field == "avg" and "buckets" in path and not energy else "raw"
        if (energy and field in ["kwh", "cost"]) or (not energy and field in ["min", "max"] and "buckets" in path):
            role = "number"
        scalar(expected, actual, role)

def verify(record, reference, config):
    configuration(config)
    frame = validate_temporal(record, config["timezone"])
    body, backend = record["answer"], reference.backend
    if frame.kind == "history":
        query = parse_qs(urlparse(record["path"]).query, keep_blank_values=True)
        raw_maximum = query.get("points", ["300"])
        if len(raw_maximum) != 1 or not raw_maximum[0].isascii() or not raw_maximum[0].isdecimal() or int(raw_maximum[0]) > (1 << 64) - 1:
            raise OracleError("invalid points URL parameter")
        expected = series(reference.history, backend, query["point"][0], frame.from_ms, frame.to_ms,
                          min(2000, max(10, int(raw_maximum[0]))))
    else:
        expected = {key: config[key] for key in ["currency", "timezone", "meters"]}
        if frame.kind == "energy":
            expected.update(step=frame.step, **{"from": frame.from_ms, "to": frame.to_ms}, buckets=[])
            for index, start in enumerate(frame.starts):
                end = frame.starts[index + 1] if index + 1 < len(frame.starts) else frame.to_ms
                values = amounts(reference.energy, backend, start, end)
                expected["buckets"].append({"start": start, "meters": {key: rounded(value) for key, value in values.items()}})
        else:
            since = reference.energy.execute("SELECT MIN(hour) FROM energy_hour").fetchone()[0]
            if since is not None:
                expected["since"] = since
            for name, (start, end) in frame.periods.items():
                expected[name] = period(reference.energy, backend, config["meters"], start, end)
            if frame.projection_required:
                projection_interval(frame, expected["month"]["total"], body["month_projection"])
                # Already verified against independent SQL values and one common
                # possible instant; the remaining comparison checks exact shape.
                expected["month_projection"] = body["month_projection"]
    compare(expected, body, energy=frame.kind != "history")
    return frame
