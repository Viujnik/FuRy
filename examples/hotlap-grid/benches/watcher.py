"""Measure idle filesystem scanning using the actual companion binary."""

import select
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def main():
    binary = sys.argv[1]
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        for track in range(16):
            folder = directory / str(track)
            folder.mkdir()
            for ghost in range(32):
                (folder / f"{ghost}.ghost").write_bytes(b"bench")
        for service, options in [
            ("watch", []),
            ("watch with UI", ["--site", "http://127.0.0.1:9", "--port", free_port()]),
        ]:
            process = subprocess.Popen([binary, directory, *options], stdout=subprocess.PIPE)
            try:
                ready, _, _ = select.select([process.stdout], [], [], 5)
                assert ready and process.stdout.readline()
                memory = []
                cpu = []
                for _ in range(12):
                    result = subprocess.check_output(
                        ["ps", "-o", "rss=,pcpu=", "-p", str(process.pid)], text=True,
                    )
                    rss, percent = result.split()
                    memory.append(int(rss))
                    cpu.append(float(percent))
                    time.sleep(0.25)
                print(f"{service} | 512 files | max sampled RSS {max(memory)} KiB "
                      f"| sampled CPU median {statistics.median(cpu):.2f}%")
            finally:
                process.terminate()
                process.wait(timeout=6)


def free_port():
    import socket
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return str(sock.getsockname()[1])


if __name__ == "__main__":
    main()
