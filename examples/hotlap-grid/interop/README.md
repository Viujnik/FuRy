# A record shared by Python, Go and C++

Each process declares the same fields in its own language. Python starts with a signed 64-bit identifier, UTF-8 text and a nullable note. Go and C++ each increment the identifier and append their name to the pilot field. Python reads the final frame and verifies the value and wire version.

```
Python encode → Go decode and encode → C++ decode and encode → Python decode
```

The runner saves each process's output to a file. It checks Unicode, a 64-bit ID above JavaScript's safe integer range, and distinct null and empty strings. The C++ site serves a separate `Lap` model from PostgreSQL with the same core through `Accept: application/vnd.fury`.

```sh
FURY_PYTHON=python3.14 bash scripts/check-bindings.sh
GOEXPERIMENT=cgocheck2 bash examples/hotlap-grid/interop/run.sh
```

[Python model](python/relay.py) · [Go model](go/main.go) · [C++ model](cpp/main.cpp)
