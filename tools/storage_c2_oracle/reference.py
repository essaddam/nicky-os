"""Independent SQLite queries over a frozen, explicitly selected synthetic fixture."""
from pathlib import Path
import sqlite3
from .errors import OracleError
from .projection import round_amount

TS_MAX = (1 << 44) - 1
H = 3_600_000

def samples(c, backend, pid, lo, hi):
    lo, hi = min(lo, TS_MAX), min(hi, TS_MAX)
    if backend == "turso":
        return "id BETWEEN ? AND ?", ((pid << 44) + lo, (pid << 44) + hi)
    return "point_id=? AND ts BETWEEN ? AND ?", (pid, lo, hi)

def decode(row):
    if row is None:return None
    ts,kind,num,txt=row
    v=bool(num) if kind=='b' and num is not None else int(num) if kind=='i' and num is not None else num if kind=='f' else txt if kind=='t' and txt is not None else None
    return [max(ts,0),v]

def series(c,backend,point,lo,hi,maximum):
    answer={'point':point,'from':lo,'to':hi,'total':0,'before':None,'first':None,'last':None,'raw':[],'buckets':[],'truncated':False}
    catalog='catalog' if backend=='turso' else 'points'
    found=c.execute(f'SELECT id FROM {catalog} WHERE point=?',(point,)).fetchone()
    if found is None:return answer
    pid=found[0]
    if lo>0:
        where,args=samples(c,backend,pid,0,lo-1)
        answer['before']=decode(c.execute('SELECT ts,kind,num,txt FROM samples WHERE '+where+' ORDER BY ts DESC LIMIT 1',args).fetchone())
    where,args=samples(c,backend,pid,lo,hi)
    total,numeric=c.execute('SELECT COUNT(*),COUNT(num) FROM samples WHERE '+where,args).fetchone()
    answer['total']=total
    for edge,order in [('first','ASC'),('last','DESC')]:answer[edge]=decode(c.execute('SELECT ts,kind,num,txt FROM samples WHERE '+where+' ORDER BY ts '+order+' LIMIT 1',args).fetchone())
    if total<=maximum:
        answer['raw']=[decode(r) for r in c.execute('SELECT ts,kind,num,txt FROM samples WHERE '+where+' ORDER BY ts',args)]
    elif numeric:
        width=max((hi-lo)//maximum,1)
        rows=c.execute('SELECT MIN(ts),AVG(num),MIN(num),MAX(num),COUNT(*) FROM samples WHERE '+where+' AND num IS NOT NULL GROUP BY (ts-?)/? ORDER BY 1',(*args,lo,width))
        answer['buckets']=[dict(zip(['ts','avg','min','max','count'],r)) for r in rows]
    else:
        answer['raw']=[decode(r) for r in c.execute('SELECT ts,kind,num,txt FROM samples WHERE '+where+' ORDER BY ts DESC LIMIT ?',(*args,maximum))][::-1];answer['truncated']=True
    return answer


def amounts(connection, backend, lo, hi):
    if backend == "turso":
        rows = connection.execute("SELECT m.meter,SUM(e.kwh),SUM(e.cost) FROM energy_hour e JOIN meter_state m ON m.id=e.meter_id WHERE e.id>=? AND e.id<? AND e.hour>=? AND e.hour<? GROUP BY m.meter", ((lo//H)*1024, ((hi+H-1)//H)*1024, lo, hi))
    else:
        rows = connection.execute("SELECT meter,SUM(kwh),SUM(cost) FROM energy_hour WHERE hour>=? AND hour<? GROUP BY meter", (lo, hi))
    return {meter: {"kwh": kwh, **({"cost": cost} if cost is not None else {})} for meter, kwh, cost in rows}


def rounded(amount):
    return {key: round_amount(value) for key, value in amount.items()}


def sum_amounts(values):
    priced = [value["cost"] for value in values if "cost" in value]
    return {"kwh": sum(value["kwh"] for value in values), **({"cost": sum(priced)} if priced else {})}


def period(connection, backend, meters, lo, hi):
    values = amounts(connection, backend, lo, hi)
    roles = {}
    for role in ["grid", "total", "circuit"]:
        ids = [meter["id"] for meter in meters if meter["role"] == role]
        if ids:
            roles[role] = sum_amounts([values[key] for key in ids if key in values])
    total = roles.get("grid", roles.get("total", roles.get("circuit", {"kwh": 0.0})))
    if "grid" in roles and "total" in roles and roles["total"]["kwh"] > roles["grid"]["kwh"]:
        total = roles["total"]
    result = {"from": lo, "to": hi, "total": rounded(total), "meters": {key: rounded(value) for key, value in values.items()}}
    if "total" in roles and "circuit" in roles:
        whole, circuits = roles["total"], roles["circuit"]
        remaining = {"kwh": max(0.0, whole["kwh"] - circuits["kwh"])}
        if "cost" in whole and "cost" in circuits:
            remaining["cost"] = max(0.0, whole["cost"] - circuits["cost"])
        result["unmeasured"] = rounded(remaining)
    return result


class Reference:
    def __init__(self, root, backend):
        if backend not in ["sqlite", "turso"]:
            raise OracleError("unknown fixture backend")
        self.backend = backend
        root = Path(root)
        def connect(name):
            connection = sqlite3.connect((root / name).resolve().as_uri() + "?mode=ro", uri=True)
            connection.execute("PRAGMA query_only=1")
            return connection
        self.history = connect("moli.db" if backend == "turso" else "history.db")
        try:
            self.energy = self.history if backend == "turso" else connect("energy.db")
        except Exception:
            self.history.close()
            raise

    def close(self):
        if self.energy is not self.history:
            self.energy.close()
        self.history.close()
