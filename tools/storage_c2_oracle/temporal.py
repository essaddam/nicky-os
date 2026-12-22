"""Time grids derived from requests, recorded clock bounds and expected timezone."""
from __future__ import annotations

from dataclasses import dataclass, field
from datetime import date, datetime, time, timedelta, timezone
from math import isfinite
from urllib.parse import parse_qs, urlparse
from zoneinfo import ZoneInfo

from .errors import OracleError

HOUR = 3_600_000
MAX_COUNT = {"hour": 24 * 366, "day": 3660, "month": 600}
DEFAULT_COUNT = {"hour": 24, "day": 30, "month": 12}


@dataclass(frozen=True)
class Frame:
    kind: str
    step: str | None = None
    from_ms: int | None = None
    to_ms: int | None = None
    starts: tuple[int, ...] = ()
    clock_lo: int = 0
    clock_hi: int = 0
    periods: dict = field(default_factory=dict)
    projection_required: bool = False


def integer(value, label):
    if type(value) is not int or not 0 <= value <= (1 << 64) - 1:
        raise OracleError(f"{label}: unsigned integer required")
    return value


def _field(mapping, key):
    if not isinstance(mapping, dict) or key not in mapping:
        raise OracleError(f"missing object field {key}")
    return mapping[key]


def _one(query, key, default=None):
    values = query.get(key)
    if values is None:
        if default is None:
            raise OracleError(f"missing URL field {key}")
        return default
    if len(values) != 1:
        raise OracleError(f"duplicate URL field {key}")
    return values[0]


def _usize(value, label):
    if not value.isascii() or not value.isdecimal():
        raise OracleError(f"{label}: nonnegative decimal URL integer required")
    return integer(int(value), label)


def _milliseconds(instant):
    return max(0, int(instant.timestamp() * 1000))


def _day_start(day, zone):
    naive = datetime.combine(day, time())
    exact, forward = [], []
    for fold in [0, 1]:
        candidate = naive.replace(tzinfo=zone, fold=fold).astimezone(timezone.utc)
        back = candidate.astimezone(zone).replace(tzinfo=None)
        if back == naive:
            exact.append(candidate)
        if back >= naive:
            forward.append(candidate)
    candidates = exact or forward
    if not candidates:
        raise OracleError("no compatible calendar day start")
    return _milliseconds(min(candidates))


def floor(at, step, zone):
    if step == "hour":
        return at - at % HOUR
    local = datetime.fromtimestamp(at / 1000, timezone.utc).astimezone(zone)
    day = local.date()
    return _day_start(day if step == "day" else day.replace(day=1), zone)


def next_start(start, step, zone):
    if step == "hour":
        return start + HOUR
    day = datetime.fromtimestamp(start / 1000, timezone.utc).astimezone(zone).date()
    if step == "day":
        day += timedelta(days=1)
    else:
        day = date(day.year + (day.month == 12), day.month % 12 + 1, 1)
    return _day_start(day, zone)


def _segments(lo, hi, step, zone):
    for _ in range(4096):
        current = floor(lo, step, zone)
        end = next_start(current, step, zone)
        if end <= lo:
            raise OracleError("calendar failed to advance")
        yield lo, min(hi, end - 1), current
        if end > hi:
            return
        lo = end
    raise OracleError("recorded interval spans too many calendar periods")


def _series_frames(lo, hi, step, count, zone):
    for clock_lo, clock_hi, current in _segments(lo, hi, step, zone):
        start = current
        for _ in range(1, count):
            if start == 0:
                break
            start = floor(start - 1, step, zone)
        to = next_start(current, step, zone)
        starts, cursor = [], start
        while cursor < to:
            starts.append(cursor)
            cursor = next_start(cursor, step, zone)
            if len(starts) > 9000:
                raise OracleError("energy grid exceeds production bucket limit")
        yield Frame("energy", step, start, to, tuple(starts), clock_lo, clock_hi)


def _summary_frames(lo, hi, zone):
    for clock_lo, clock_hi, today in _segments(lo, hi, "day", zone):
        yesterday = floor(max(0, today - 1), "day", zone)
        month = floor(clock_lo, "month", zone)
        previous = floor(max(0, month - 1), "month", zone)
        periods = {"today": (today, next_start(today, "day", zone)),
                   "yesterday": (yesterday, today),
                   "month": (month, next_start(month, "month", zone)),
                   "last_month": (previous, month)}
        threshold = month + 24 * HOUR
        cuts = [clock_lo] + ([threshold] if clock_lo < threshold <= clock_hi else []) + [clock_hi + 1]
        for start, end in zip(cuts, cuts[1:]):
            yield Frame("summary", clock_lo=start, clock_hi=end - 1,
                        periods=periods, projection_required=start >= threshold)


def _matches(body, frame):
    if frame.kind == "energy":
        if _field(body, "step") != frame.step:
            return False
        if integer(_field(body, "from"), "from") != frame.from_ms or integer(_field(body, "to"), "to") != frame.to_ms:
            return False
        buckets = _field(body, "buckets")
        if not isinstance(buckets, list):
            raise OracleError("buckets must be an array")
        return tuple(integer(_field(v, "start"), "bucket.start") for v in buckets) == frame.starts
    for name, bounds in frame.periods.items():
        value = _field(body, name)
        if (integer(_field(value, "from"), name + ".from"), integer(_field(value, "to"), name + ".to")) != bounds:
            return False
    return ("month_projection" in body) == frame.projection_required


def validate_temporal(record, timezone_name="Europe/Paris"):
    if record.get("status") != 200:
        raise OracleError("only successful data responses can qualify")
    lo = integer(_field(record, "request_started_ms"), "request_started_ms")
    hi = integer(_field(record, "body_received_ms"), "body_received_ms")
    if hi < lo:
        raise OracleError("recorded client clock interval is reversed")
    body = _field(record, "answer")
    if not isinstance(body, dict):
        raise OracleError("response must be an object")
    url = urlparse(_field(record, "path"))
    query = parse_qs(url.query, keep_blank_values=True)
    if url.path == "/api/history":
        point = _one(query, "point")
        try:
            hours = float(_one(query, "hours", "24"))
        except ValueError as error:
            raise OracleError("invalid hours URL parameter") from error
        hours = hours if isfinite(hours) else 24.0
        span = int(min(max(hours, 1 / 60), 24 * 366) * HOUR)
        to = integer(_field(body, "to"), "to")
        if not lo <= to <= hi or integer(_field(body, "from"), "from") != max(0, to - span) or _field(body, "point") != point:
            raise OracleError("history window or point does not match the request clock and URL")
        return Frame("history", from_ms=max(0, to - span), to_ms=to, clock_lo=lo, clock_hi=hi)
    try:
        zone = ZoneInfo(timezone_name)
    except Exception as error:
        raise OracleError("invalid expected timezone") from error
    if url.path == "/api/energy/series":
        step = _one(query, "step")
        if step not in MAX_COUNT:
            raise OracleError("unsupported energy step")
        count = _usize(_one(query, "count", str(DEFAULT_COUNT[step])), "count")
        frames = _series_frames(lo, hi, step, min(max(count, 1), MAX_COUNT[step]), zone)
    elif url.path == "/api/energy":
        frames = _summary_frames(lo, hi, zone)
    else:
        raise OracleError("response is outside the history/energy oracle scope")
    for frame in frames:
        if _matches(body, frame):
            return frame
    raise OracleError("response periods, grid, step, count or projection presence do not match the independent request contract")
