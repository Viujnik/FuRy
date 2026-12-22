from contextlib import contextmanager
from concurrent.futures import ThreadPoolExecutor
import hashlib
import http.client
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import parse_qs, urlencode, urlsplit


def request(origin, method, route, body=None, headers=None, status=200):
    url = urlsplit(origin)
    connection = http.client.HTTPConnection(url.hostname, url.port, timeout=6)
    try:
        connection.request(method, route, body=body, headers=headers or {})
        response = connection.getresponse()
        data = response.read()
        expected = status if isinstance(status, tuple) else (status,)
        if response.status not in expected:
            raise AssertionError((method, route, status, response.status, data[:300]))
        return dict(response.getheaders()), data
    finally:
        connection.close()


def get(origin, path):
    return json.loads(request(origin, "GET", path)[1])


def post(origin, path, body=None, headers=None, status=200):
    options = {"Origin": origin}
    options.update(headers or {})
    if isinstance(body, dict):
        options["Content-Type"] = "application/json"
        body = json.dumps(body).encode()
    return request(origin, "POST", path, body=body, headers=options, status=status)[1]


def db(pg_socket, sql):
    subprocess.run(
        ["psql", "-h", pg_socket, "-U", "hotlap", "-d", "hotlap_cpp", "-v", "ON_ERROR_STOP=1", "-q"],
        input=sql.encode(), check=True,
    )


def fixture(pg_socket):
    token = secrets.token_hex(32)
    digest = hashlib.sha256(token.encode()).hexdigest()
    db(pg_socket, f"""
    INSERT INTO pilots(id,name) VALUES ('76561198000000000','Пилот проверки');
    INSERT INTO sessions(token_hash,pilot_id) VALUES ('{digest}','76561198000000000');
    """)
    return {"Cookie": "hotlap_session=" + token}


@contextmanager
def watcher(binary, directory, site):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    process = subprocess.Popen(
        [binary, directory, "--site", site, "--port", str(port)],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
    )
    origin = "http://127.0.0.1:" + str(port)
    try:
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline and process.poll() is None:
            try:
                if get(origin, "/pending") == {"file": "", "id": ""}:
                    break
            except OSError:
                time.sleep(0.05)
        else:
            raise AssertionError("Watcher did not start")
        yield origin
    finally:
        process.terminate()
        try:
            process.wait(5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        if process.stderr:
            process.stderr.close()


def check_watcher(binary, site, ghost, circuit, token):
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        path = directory / "changed.ghost"
        path.write_bytes(b"baseline")
        with watcher(binary, directory, site) as local:
            path.write_bytes(ghost[:8])
            time.sleep(0.25)
            path.write_bytes(ghost)
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                pending = get(local, "/pending")
                if pending["file"] == path.name:
                    break
                time.sleep(0.12)
            else:
                raise AssertionError("File change was not detected")
            body = urlencode({"id": pending["id"], "circuit": circuit, "lap": "1:30.001", "token": token})
            headers = {"Content-Type": "application/x-www-form-urlencoded"}
            request(local, "POST", "/publish", body, headers, status=403)
            response = json.loads(post(local, "/publish", body, headers))
            assert response["published"] and get(local, "/pending") == {"file": "", "id": ""}
        rows = get(site, "/api/board?circuit=" + circuit)
        row = next(lap for lap in rows if lap["lap_ms"] == 90001)
        assert request(site, "GET", "/api/ghost?lap=" + row["id"])[1] == ghost


def check_quota(origin, pg_socket, circuit, lap, ghost, upload):
    db(pg_socket, f"""
    INSERT INTO laps(id,circuit_id,pilot_id,lap_ms,digest,extension,size)
    SELECT md5('quota' || n), '{circuit}', '76561198000000000', 100000 + n,
           repeat(md5('quota' || n),2), '.ghost', 64 FROM generate_series(1,97) n;
    """)
    def competing(index):
        body = post(origin, lap, ghost + bytes([index]), upload, status=(201, 429))
        return "created" in json.loads(body)

    with ThreadPoolExecutor(max_workers=2) as pool:
        assert sorted(pool.map(competing, [1, 2])) == [False, True]
    assert not json.loads(post(origin, lap, ghost, upload))["created"]
    orphan = Path(os.environ["HOTLAP_GHOST_DIR"]) / ("a" * 64)
    orphan.write_bytes(b"test orphan")
    old = time.time() - 172800
    os.utime(orphan, (old, old))


def main():
    origin, pg_socket, binary = sys.argv[1:]
    headers, page = request(origin, "GET", "/")
    assert b"Hotlap Grid" in page and "Content-Security-Policy" in headers
    assert request(origin, "GET", "/", headers={"If-None-Match": headers["ETag"]}, status=304)[1] == b""
    request(origin, "GET", "/", headers={"Host": "other.invalid"}, status=400)
    assert get(origin, "/api/overview") == {"circuits": [], "recent": []}
    assert get(origin, "/api/session") == {"pilot": None}

    redirect, _ = request(origin, "GET", "/auth/steam", status=303)
    steam = urlsplit(redirect["Location"])
    assert steam.netloc == "steamcommunity.com" and steam.path == "/openid/login"
    callback = urlsplit(parse_qs(steam.query)["openid.return_to"][0])
    state = parse_qs(callback.query)["state"][0]
    assert callback.netloc == urlsplit(origin).netloc and ("hotlap_state=" + state) in redirect["Set-Cookie"]
    cancel = callback.path + "?" + callback.query + "&openid.mode=cancel"
    state_cookie = {"Cookie": "hotlap_state=" + state}
    request(origin, "GET", cancel, headers=state_cookie, status=303)
    request(origin, "GET", cancel, headers=state_cookie, status=400)

    auth = fixture(pg_socket)
    sample = {"track": "Monza", "track_id": "monza", "layout": "default", "car": "ks_mazda_mx5_nd", "revision": "1.16.4"}
    post(origin, "/api/circuits", sample, status=401)
    post(origin, "/api/circuits", sample, {**auth, "Origin": "http://other.invalid"}, status=403)
    circuit = json.loads(post(origin, "/api/circuits", sample, auth, status=201))["id"]
    post(origin, "/api/circuits", sample, auth, status=409)
    other = json.loads(post(origin, "/api/circuits", {**sample, "revision": "mod-2"}, auth, status=201))
    assert other["id"] != circuit and len(get(origin, "/api/circuits?q=Monza")) == 2

    post(origin, "/api/profile", {"name": "Лин"}, auth)
    ghost = b"HOTLAP CONTRACT SAMPLE\x00" + bytes(range(128))
    lap = "/api/laps?circuit=" + circuit + "&lap_ms=84591&extension=.ghost"
    upload = {**auth, "Content-Type": "application/octet-stream"}
    first = json.loads(post(origin, lap, ghost, upload, status=201))
    assert first["created"]
    assert json.loads(post(origin, lap, ghost, upload)) == {"id": first["id"], "created": False}
    post(origin, lap.replace("84591", "84592"), ghost, upload, status=409)
    post(origin, lap.replace(".ghost", ".exe"), ghost, upload, status=415)
    post(origin, lap, b"", upload, status=422)
    raw, contents = request(origin, "GET", "/api/ghost?lap=" + first["id"])
    assert contents == ghost and raw["Content-Disposition"].endswith('.ghost"')
    wire, contents = request(origin, "GET", "/api/board?circuit=" + circuit, headers={"Accept": "application/vnd.fury"})
    assert wire["Content-Type"] == "application/vnd.fury" and contents[4:6] == b"F\x03"
    assert get(origin, "/api/board?circuit=" + circuit)[0]["pilot"] == "Лин"

    token = json.loads(post(origin, "/api/device", headers=auth, status=201))["token"]
    device = {"Content-Type": "application/octet-stream", "Authorization": "Bearer " + token}
    post(origin, "/api/circuits", sample, device, status=401)
    check_watcher(binary, origin, ghost + b"RACE", circuit, token)
    post(origin, "/api/device/revoke", headers=auth, status=204)
    post(origin, lap, ghost, device, status=401)
    assert len(get(origin, "/api/overview")["recent"]) == 2
    check_quota(origin, pg_socket, circuit, lap, ghost, upload)
    db(pg_socket, """
        INSERT INTO circuits(id,track,track_id,layout,car,revision)
        SELECT md5('directory' || n),'A' || n,'a' || n,'default','fixture','1'
        FROM generate_series(1,61) n;
    """)
    assert all(row["id"] != circuit for row in get(origin, "/api/overview")["circuits"])
    assert get(origin, "/api/circuit?id=" + circuit)["revision"] == "1.16.4"
    post(origin, "/api/logout", headers=auth, status=204)
    post(origin, lap, ghost, upload, status=401)
    print("Hotlap HTTP, Steam redirect/state, PostgreSQL, FuRy, device scope and automatic file watcher passed")


if __name__ == "__main__":
    main()
