# fury-ffi

The native interface exposes the Rust codec to other languages. Go uses cgo and C++ links the same library. The [public header](include/fury/abi.h) describes the shared layout. For native PostgreSQL calls use the [adapter library](../fury-postgres/README.md#native-clients).

```sh
bash examples/go/run.sh memory
bash scripts/test-postgres-local.sh native
cargo test --locked -p fury-ffi
cargo bench --locked -p fury-ffi --bench native
```

The Go examples use Go 1.22 or newer and a C compiler on macOS or Linux. The codec exports are independent of database drivers. A caller can project rows from any driver into the same model and encode them as a page.

## ABI version 1

1. Check `fury_abi_version()` and compile a named scalar schema with `fury_schema_new`. Each descriptor specifies the field name, kind and nullability. Names and values passed as pointers are readable for the duration of the call.
2. `fury_encode_page` takes complete rows in schema order. Rust owns the returned bytes until `fury_buffer_free`.
3. `fury_decode_page` accepts a bounded v2 or v3 page. It returns a Rust-owned page. `fury_page_view` borrows its data until `fury_page_free`. Cells are row-major and string or byte cells reference the backing input by offset and length.
4. Release each successful output once. Complete all calls using a schema before releasing it. Exported buffers and views are read-only. Output slots must be writable, disjoint from the inputs and free of earlier allocations.

An input cell is present or explicitly null. The result also represents a missing field. Signed integers use sign-extended two's complement in `bits[0]` and floats use their IEEE bit patterns. A date is a signed day count since 1970-01-01, and a timestamp is a signed microsecond count since that epoch. UUID stores the first and second little-endian 64-bit groups of the canonical 16 bytes. Strings use UTF-8.

Status codes and size limits belong to the ABI. A call that returns a failure leaves an empty output slot if it received a valid slot. Raw pointers remain part of the foreign caller's safety contract. The native tests cover v2/v3 compatibility, all supported scalar types, malformed frame data, and resource limits. [Rust safety contract](src/lib.rs)

The [ABI 1 build checks](../docs/readiness/evidence/2A.md) used Go 1.26.0 with `cgocheck2` and C++20. The PostgreSQL library resolves pin-project-lite 0.2.19 through Tokio and SQLx. Python, Go and C++ returned identical 185-byte pages for the live query.

The PostgreSQL library also provides `fury_pg_fetch_rows`. It transfers the adapter's page allocation into a decoded `FuryPage`. Read it with `fury_page_view` and release it with `fury_page_free`. The handle owns its storage independently of the schema and pool. Use `fury_pg_fetch_page` if you need the encoded bytes as a standalone buffer. [PostgreSQL header](../fury-postgres/ffi/include/fury/postgres_abi.h)
