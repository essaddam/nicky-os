"""Field-specific numeric rules: exact typed values, tolerance only for averages."""
import math
from .errors import OracleError


def scalar(expected, actual, role="raw"):
    if role in ["average", "number"]:
        numeric = type(expected) in [int, float] and type(actual) in [int, float]
        valid = numeric and math.isfinite(expected) and math.isfinite(actual)
        if valid:
            valid = math.isclose(expected, actual, rel_tol=1e-10, abs_tol=1e-9) if role == "average" else expected == actual
    else:
        valid = type(expected) is type(actual) and expected == actual
        if type(expected) is float:
            valid = valid and math.isfinite(expected) and math.isfinite(actual)
    if not valid:
        raise OracleError(f"{role}: expected {expected!r}, observed {actual!r}")
