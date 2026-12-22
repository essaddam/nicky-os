"""Require one recorded instant to explain every rounded projected amount."""
import math
from .errors import OracleError


def round_amount(value):
    if not math.isfinite(value):
        raise OracleError("non-finite projected amount")
    return math.copysign(math.floor(abs(value) * 1000 + 0.5) / 1000, value)


def _first(lo, hi, predicate):
    end = hi + 1
    while lo < end:
        middle = (lo + end) // 2
        if predicate(middle):
            end = middle
        else:
            lo = middle + 1
    return lo


def _amount_interval(lo, hi, value_at, desired, negative):
    # Sign-normalize so the rounded projection is non-increasing over time.
    sign = -1 if negative else 1
    target = sign * desired
    value = lambda instant: sign * value_at(instant)
    first = _first(lo, hi, lambda instant: value(instant) <= target)
    after = _first(lo, hi, lambda instant: value(instant) < target)
    if first > hi or first == after or value(first) != target:
        raise OracleError("projection has no matching recorded instant")
    return first, after - 1


def projection_interval(frame, base, projection):
    if not isinstance(projection, dict) or projection.keys() != base.keys():
        raise OracleError("projection fields must match the independently computed amount")
    start, end = frame.periods["month"]
    lo, hi = frame.clock_lo, frame.clock_hi
    if not frame.projection_required or lo - start < 24 * 3_600_000:
        raise OracleError("projection is not permitted before the first 24 hours")
    for key, amount in base.items():
        desired = projection[key]
        if type(desired) not in [int, float] or not math.isfinite(desired):
            raise OracleError("projection amount must be a finite JSON number")
        if round_amount(desired) != desired:
            raise OracleError("projection must use the contract's three decimal display rounding")
        def value_at(instant):
            factor = (end - start) / (instant - start)
            return round_amount(amount * factor)
        if amount == 0:
            if desired != 0:
                raise OracleError("zero source amount has a nonzero projection")
            continue
        a, b = _amount_interval(lo, hi, value_at, desired, amount < 0)
        lo, hi = max(lo, a), min(hi, b)
        if lo > hi:
            raise OracleError("projection fields require incompatible instants")
    return lo, hi
