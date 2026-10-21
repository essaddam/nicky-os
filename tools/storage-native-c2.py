#!/usr/bin/env python3
"""Compare the real native Moli binary on a private shape and synthetic data only."""
import argparse
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import platform
import socket
import subprocess
import tempfile
import time
import urllib.parse

MAX_BODY = 8 * 1024 * 1024
HOUR_MS = 3_600_000


def file_sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def require_fresh_fixtures(metadata, now_ms):
    """A completed-hour fixture may omit the current partial hour only."""
    hour = now_ms // HOUR_MS * HOUR_MS
    for backend, data in metadata.items():
        if data["energy_to"] != hour or not 0 <= now_ms - data["to"] < HOUR_MS:
            raise RuntimeError(f"{backend}: stale fixture; prepare a new paired dataset")
        if data["energy_from"] > hour - 167 * HOUR_MS:
            raise RuntimeError(f"{backend}: incomplete completed hours for energy168h")
        if data.get("events_from", now_ms) > now_ms - 720 * HOUR_MS:
            raise RuntimeError(f"{backend}: incomplete thirty-day event fixture")


def trace_response(destination, backend, path, phase, started_ms, received_ms, duration, answer, size, status=200):
    """Save complete synthetic responses after the HTTP timing has stopped."""
    record = {"backend": backend, "path": path, "phase": phase,
              "request_started_ms": started_ms, "body_received_ms": received_ms,
              "duration_ms": duration, "response_bytes": size, "status": status, "answer": answer}
    with destination.open("a") as output:
        output.write(json.dumps(record, separators=(",", ":"), allow_nan=False) + "\n")


def quantiles(values):
    values = sorted(values)
    return {"n": len(values), "p50_ms": values[math.ceil(len(values) * .5) - 1],
            "p95_ms": values[math.ceil(len(values) * .95) - 1], "max_ms": values[-1]}


def cpu_time(pid):
    text = subprocess.check_output(["ps", "-p", str(pid), "-o", "time="], text=True).strip()
    result = 0.0
    for part in text.split(":"):
        result = result * 60 + float(part)
    return result


def memory(pid, destination):
    destination.mkdir()
    rss = int(subprocess.check_output(["ps", "-p", str(pid), "-o", "rss="], text=True)) * 1024
    result = {"rss_bytes": rss}
    if platform.system() == "Darwin":
        for name, command in (
            ("vmmap", ["vmmap", "-summary", str(pid)]),
            ("footprint", ["footprint", "-j", str(destination / "footprint.json"), "-p", str(pid)]),
        ):
            with (destination / f"{name}.txt").open("w") as output:
                process = subprocess.run(command, stdout=output, stderr=subprocess.STDOUT, check=False)
                result[f"{name}_exit"] = process.returncode
    else:
        status = Path(f"/proc/{pid}/status").read_text()
        for line in status.splitlines():
            if line.startswith(("RssAnon:", "VmSwap:")):
                key, amount, _unit = line.split()
                result[key.rstrip(":")] = int(amount) * 1024
    return result


def positive_energy(value):
    if isinstance(value, dict):
        return any((key == "kwh" and isinstance(item, (int, float)) and item > 0)
                   or positive_energy(item) for key, item in value.items())
    if isinstance(value, list):
        return any(positive_energy(item) for item in value)
    return False


class Server:
    def __init__(self, binary, data, backend, config, trace=False):
        self.data, self.backend = data, backend
        self.directory = data.parent / f"run-{backend}-{time.time_ns()}"
        self.directory.mkdir()
        self.trace_path = self.directory / "http-responses.jsonl" if trace else None
        self.phase = {"kind": "boot"}
        with socket.socket() as reserved:
            reserved.bind(("127.0.0.1", 0))
            self.port = reserved.getsockname()[1]
        self.log = (self.directory / "server.log").open("w")
        self.config = self.directory / "moli.toml"
        self.config.write_text(config.replace("LISTEN", f"127.0.0.1:{self.port}"))
        before = time.perf_counter()
        self.process = subprocess.Popen([str(binary), "--config", str(self.config), "serve"],
                                        env={"PATH": os.environ["PATH"], "RUST_LOG": "warn"},
                                        stdout=self.log, stderr=subprocess.STDOUT)
        try:
            deadline = before + 30
            while time.perf_counter() < deadline:
                if self.process.poll() is not None:
                    raise RuntimeError(f"{backend}: process exited {self.process.returncode}; {self.directory}")
                try:
                    _duration, health, _size = self.get("/api/health")
                    if health["stats"]["devices"] >= 3024:
                        self.boot_ms = (time.perf_counter() - before) * 1000
                        break
                except (OSError, http.client.HTTPException):
                    pass
                time.sleep(.005)
            else:
                raise RuntimeError(f"{backend}: boot timed out; {self.directory}")
        except BaseException:
            self.close()
            raise

    def get(self, path):
        if isinstance(path, list):
            results = [self.get(item) for item in path]
            return sum(item[0] for item in results), {"series": [item[1] for item in results]}, sum(item[2] for item in results)
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=30)
        started_ms = time.time_ns() // 1_000_000
        before = time.perf_counter()
        try:
            connection.request("GET", path, headers={"Connection": "close"})
            response = connection.getresponse()
            body = response.read(MAX_BODY + 1)
            duration = (time.perf_counter() - before) * 1000
            received_ms = time.time_ns() // 1_000_000
            if len(body) > MAX_BODY:
                raise RuntimeError(f"{self.backend}: {path}: HTTP{response.status}, {len(body)}bytes")
            answer = json.loads(body)
            if self.trace_path is not None:
                trace_response(self.trace_path, self.backend, path, self.phase,
                               started_ms, received_ms, duration, answer, len(body), response.status)
            if response.status != 200:
                raise RuntimeError(f"{self.backend}: {path}: HTTP{response.status}, {len(body)}bytes")
            if path.startswith("/api/energy") and not positive_energy(answer):
                raise RuntimeError(f"{self.backend}: empty energy fixture for {path}")
            return duration, answer, len(body)
        finally:
            connection.close()

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=15)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
                raise RuntimeError(f"{self.backend}: graceful shutdown timed out")
        self.log.close()
        if self.process.returncode != 0:
            raise RuntimeError(f"{self.backend}: nonzero shutdown {self.process.returncode}")


def config_for(data, backend, shape):
    config = f'''[server]
listen = "LISTEN"
data_dir = {json.dumps(str(data))}
worker_threads = 1
demo = true
history_days = 31
[storage]
hot_backend = "{backend}"
[automations]
timezone = "Europe/Paris"
[[driver]]
id = "fixture"
kind = "demo"
[driver.options]
fixture = {json.dumps(str(data / "devices.json"))}
tick_s = 86400
timezone = "Europe/Paris"
[energy]
timezone = "Europe/Paris"
'''
    for meter in range(shape["energy_meters"]):
        role = "total" if meter == 0 else "circuit"
        config += f'''[[energy.meter]]
id = "meter{meter}"
name = "Meter{meter}"
point = "fixture:meter{meter}/e"
role = "{role}"
price = 0.2
'''
    return config


def cases_for(metadata):
    def history(point, hours, points=300):
        return "/api/history?" + urllib.parse.urlencode({"point": point, "hours": hours, "points": points})
    return {"health": "/api/health", "system": "/api/system",
            "busy_1d": history(metadata["busy"], 24), "power_1d": history(metadata["power"], 24),
            "power_7d": history(metadata["power"], 168, 2000), "stable_1d": history(metadata["stable"], 24),
            "median_1d": history(metadata["median"], 24), "events_720h": history(metadata["events"], 720, 2000),
            "dashboard_20": [history(point, 24, 90) for point in metadata["sparklines"]],
            "energy_summary": "/api/energy", "energy_24h": "/api/energy/series?step=hour&count=24", "energy_168h": "/api/energy/series?step=hour&count=168",
            "energy_30d": "/api/energy/series?step=day&count=30",
            "energy_12m": "/api/energy/series?step=month&count=12"}


def prepare(args, root):
    source_hash = hashlib.sha256(args.shape.read_bytes()).hexdigest()
    shape = json.loads(args.shape.read_text())
    expected = len(shape["series"]) * shape["replicas"]
    if expected != 3024:
        raise RuntimeError("this comparison expects the approved 3024-point D13 shape")
    metadata = {}
    (root / "input.json").write_text(json.dumps({"shape_sha256": source_hash}))
    anchor = int(time.time() * 1000)
    for backend in ("sqlite", "turso"):
        data = root / backend
        with (root / f"seed-{backend}.log").open("w") as output:
            subprocess.run([str(args.seed), str(args.shape), str(data), backend, str(anchor)],
                           stdout=output, stderr=subprocess.STDOUT, check=True,
                           env={"PATH": os.environ["PATH"], "TURSO_TMPDIR": str(root)})
        if hashlib.sha256(args.shape.read_bytes()).hexdigest() != source_hash:
            raise RuntimeError("the input shape changed during fixture generation")
        metadata[backend] = json.loads((data / "fixture-meta.json").read_text())
        print(json.dumps({"phase": "seed", **metadata[backend]}), flush=True)
    for key in ("points", "samples", "energy_meters", "energy_hours", "from", "to", "energy_from", "energy_to"):
        if metadata["sqlite"][key] != metadata["turso"][key]:
            raise RuntimeError(f"fixture mismatch: {key}")
    return shape, metadata, source_hash


def measure(args, root, shape, metadata, output):
    measurements = []
    paths = cases_for(metadata["sqlite"])
    for iteration in range(args.repetitions):
        if args.require_fresh_fixtures:
            require_fresh_fixtures(metadata, time.time_ns() // 1_000_000)
        servers = []
        try:
            for backend in ("sqlite", "turso"):
                server = Server(args.binary, root / backend, backend,
                                config_for(root / backend, backend, shape), args.trace_responses)
                servers.append(server)
            time.sleep(3)  # Finish first publications and bounded recorder flushes.
            baseline = {server.backend: cpu_time(server.process.pid) for server in servers}
            before = time.perf_counter()
            time.sleep(args.idle_seconds)
            elapsed = time.perf_counter() - before
            results = {}
            for server in servers:
                results[server.backend] = {"boot_ms": server.boot_ms,
                    "idle_cpu_percent": (cpu_time(server.process.pid)-baseline[server.backend])/elapsed*100,
                    "memory_before_reads": memory(server.process.pid, server.directory / "memory-before"),
                    "requests": {}, "directory": str(server.directory)}
            for name, path in paths.items():
                if args.require_fresh_fixtures:
                    require_fresh_fixtures(metadata, time.time_ns() // 1_000_000)
                samples = {server.backend: [] for server in servers}
                sizes = {}
                for _warmup in range(3):
                    for server in servers:
                        server.phase = {"round": iteration, "case": name,
                                        "kind": "warmup", "sample": _warmup}
                        server.get(path)
                for sample in range(args.requests):
                    order = servers if sample % 2 else list(reversed(servers))
                    for server in order:
                        server.phase = {"round": iteration, "case": name,
                                        "kind": "measurement", "sample": sample}
                        duration, answer, size = server.get(path)
                        if "error" in answer:
                            raise RuntimeError(f"{name}: application error")
                        samples[server.backend].append(duration)
                        sizes[server.backend] = size
                for backend, values in samples.items():
                    results[backend]["requests"][name] = {**quantiles(values), "response_bytes": sizes[backend]}
            for server in servers:
                results[server.backend]["memory_after_reads"] = memory(server.process.pid, server.directory / "memory-after")
                if server.trace_path is not None:
                    results[server.backend]["responses"] = {
                        "path": str(server.trace_path),
                        "sha256": file_sha256(server.trace_path)}
            if args.require_fresh_fixtures:
                require_fresh_fixtures(metadata, time.time_ns() // 1_000_000)
            measurements.append(results)
            (output / "measurements.json").write_text(json.dumps(measurements, indent=2))
            print(json.dumps({"phase": "measurement", "iteration": iteration, "results": results}), flush=True)
        finally:
            failures = []
            for server in reversed(servers):
                try:
                    server.close()
                except BaseException as error:
                    failures.append(error)
            if failures:
                raise failures[0]
    return measurements


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shape", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--seed", type=Path, required=True)
    parser.add_argument("--reuse", type=Path, help="reuse this tool's previous synthetic fixtures after checking their shape fingerprint")
    parser.add_argument("--repetitions", type=int, default=3)
    parser.add_argument("--requests", type=int, default=101)
    parser.add_argument("--idle-seconds", type=float, default=30)
    parser.add_argument("--trace-responses", action="store_true",
                        help="save every complete synthetic HTTP response and its real bounds")
    parser.add_argument("--require-fresh-fixtures", action="store_true",
                        help="refuse stale windows; a new paired dataset must be prepared beforehand")
    args = parser.parse_args()
    if args.repetitions < 1 or args.requests < 1 or args.idle_seconds < 1:
        parser.error("positive repetitions/requests and at least one second of idle sampling are required")
    args.shape, args.binary, args.seed = args.shape.resolve(), args.binary.resolve(), args.seed.resolve()
    binary_hash = hashlib.sha256(args.binary.read_bytes()).hexdigest()
    root = args.reuse.resolve() if args.reuse else Path(tempfile.mkdtemp(prefix="moli-c2-native-"))
    print(json.dumps({"phase": "start", "root": str(root), "load_average": os.getloadavg()}), flush=True)
    if args.reuse:
        source_hash = hashlib.sha256(args.shape.read_bytes()).hexdigest()
        if json.loads((root / "input.json").read_text())["shape_sha256"] != source_hash:
            raise RuntimeError("reused fixture shape fingerprint mismatch")
        shape = json.loads(args.shape.read_text())
        metadata = {backend: json.loads((root / backend / "fixture-meta.json").read_text()) for backend in ("sqlite", "turso")}
        for key in ("points", "samples", "energy_meters", "energy_hours", "from", "to", "energy_from", "energy_to"):
            if metadata["sqlite"][key] != metadata["turso"][key]:
                raise RuntimeError(f"reused fixture mismatch: {key}")
    else:
        shape, metadata, source_hash = prepare(args, root)
    output = root / f"results-{time.time_ns()}"
    output.mkdir()
    measurements = measure(args, root, shape, metadata, output)
    if hashlib.sha256(args.shape.read_bytes()).hexdigest() != source_hash:
        raise RuntimeError("the input shape changed during measurement")
    if hashlib.sha256(args.binary.read_bytes()).hexdigest() != binary_hash:
        raise RuntimeError("the binary changed during measurement")
    result = {"platform": platform.platform(), "shape_sha256": source_hash,
        "binary_sha256": binary_hash, "binary_bytes": args.binary.stat().st_size,
        "metadata": metadata, "measurements": measurements,
        "response_tracing": args.trace_responses,
        "fresh_fixtures_required": args.require_fresh_fixtures,
        "load_average_end": os.getloadavg(),
        "definition": "native wall-clock HTTP including connection/body; JSON parsing excluded; idle CPU one-core percent; RSS and native footprint, not Linux cgroup anonymous"}
    (output / "result.json").write_text(json.dumps(result, indent=2))
    print(json.dumps({"phase": "complete", "result": str(output / "result.json")}), flush=True)


if __name__ == "__main__":
    main()
