"""Measure the Hotlap example on its own disposable loopback instance."""

from concurrent.futures import ThreadPoolExecutor
from gzip import compress
from http.client import HTTPConnection
from pathlib import Path
from statistics import median
import subprocess
import sys
from time import perf_counter_ns
from urllib.parse import urlsplit


def seed(socket):
    sql = """
    INSERT INTO pilots(id,name)
    SELECT '76561198' || lpad(n::text,9,'0'), 'Пилот ' || n FROM generate_series(1,30) n;
    INSERT INTO circuits(id,track,track_id,layout,car,revision) VALUES
        ('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','Monza','monza','default','ks_mazda_mx5_nd','1.16.4');
    INSERT INTO laps(id,circuit_id,pilot_id,lap_ms,digest,extension,size)
    SELECT md5(n::text),'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
           '76561198' || lpad((n % 30 + 1)::text,9,'0'),
           80000 + (n % 3000), repeat(md5(n::text),2), '.ghost', 64
    FROM generate_series(1,10000) n;
    ANALYZE;
    """
    subprocess.run(
        ["psql", "-h", socket, "-U", "hotlap", "-d", "hotlap_cpp", "-q", "-v", "ON_ERROR_STOP=1"],
        input=sql.encode(), check=True,
    )


def measure(url, route, codec, count):
    connection = HTTPConnection(url.hostname, url.port, timeout=5)
    times = []
    first_byte = []
    body = b""
    try:
        for i in range(-10, count):
            start = perf_counter_ns()
            connection.request("GET", route, headers={"Accept": codec})
            response = connection.getresponse()
            headers_ready = perf_counter_ns()
            body = response.read()
            finished = perf_counter_ns()
            assert response.status == 200 and body
            if i >= 0:
                times.append(finished - start)
                first_byte.append(headers_ready - start)
    finally:
        connection.close()
    return body, times, first_byte


def percentile(values, p):
    return sorted(values)[(len(values) * p + 99) // 100 - 1] / 1e6


def main():
    origin, socket, pid, web = sys.argv[1:]
    url = urlsplit(origin)
    assert url.hostname == "127.0.0.1"
    seed(socket)
    assets = [Path(web) / name for name in ("index.html", "styles.css", "app.js", "track.webp")]
    for asset in assets:
        data = asset.read_bytes()
        print(f"{asset.name} | {len(data)} B raw | {len(compress(data, 6, mtime=0))} B gzip")
    for route, codec in [
        ("/", "text/html"),
        ("/api/overview", "application/json"),
        ("/api/board?circuit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "application/json"),
        ("/api/board?circuit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "application/vnd.fury"),
    ]:
        body, samples, first_byte = measure(url, route, codec, 160)
        print(f"{route} {codec} | {len(body)} B | p50 {median(samples)/1e6:.3f} ms "
              f"| p95 {percentile(samples,95):.3f} ms | header p95 {percentile(first_byte,95):.3f} ms")
    route = "/api/board?circuit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    start = perf_counter_ns()
    with ThreadPoolExecutor(max_workers=8) as clients:
        outcomes = list(clients.map(lambda _: measure(url, route, "application/vnd.fury", 90), range(8)))
    elapsed = (perf_counter_ns() - start) / 1e9
    timings = [sample for _, samples, _ in outcomes for sample in samples]
    print(f"8 clients | {len(timings)} timed replies | p95 {percentile(timings,95):.3f} ms | {len(timings)/elapsed:.0f} requests/s")
    rss = subprocess.check_output(["ps", "-o", "rss=", "-p", pid], text=True).strip()
    print(f"Hotlap C++ server RSS after requests: {rss} KiB")


if __name__ == "__main__":
    main()
