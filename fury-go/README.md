# FuRy for Go

Use a regular named struct with exported fields. `New[T]` compiles its schema once and can share it across goroutines. Close the returned codec when its users finish.

```go
type User struct {
    ID          int64
    DisplayName string
    Note        *string
}

codec, err := fury.New[User]()
```

Import `github.com/Viujnik/FuRy/fury-go`. Call `Encode` and `Decode` for one record, or `EncodePage` and `DecodePage` for a batch. The defaults bind `DisplayName` as `display_name`. Use a `fury` tag to rename or omit a field. Pointers encode nullable scalars. Use `fury.Date`, `fury.Timestamp` and `fury.UUID` for the corresponding core types.

The module requires Go 1.22 or later, cgo, a C toolchain and the Rust `fury-ffi` shared library on the link and runtime paths (or `fury-postgres-ffi` for PostgreSQL). The example script sets those paths and builds the library.

```sh
bash examples/go/run.sh memory
GOEXPERIMENT=cgocheck2 bash examples/go/run.sh test
bash scripts/test-postgres-local.sh native
```

Build with `-tags postgres` and enable the `fury-postgres-ffi` library to use `ConnectPostgres` and `Execute`. A codec provides `FetchOne`, `FetchAll` and `FetchPage`. Pass data as SQL parameters. For SQL null, use a nil pointer with its intended type. Calls are synchronous, and returned values own their data.

Use `db, err := fury.ConnectPostgresTimed(url, 4, 2000, 5000)` for a four-connection pool with separate 2 s acquisition and 5 s statement limits. Each integer must be in 1..2147483647. Invalid configuration returns an error and a nil pool. Timeouts return `*fury.StatusError` with code 4. After a successful connect, use `defer db.Close()`. Close waits for in-flight calls, frees the handle once and rejects subsequent operations. [Pool contract and tested versions](../docs/readiness/evidence/3A.md)

`FetchAll` and `FetchOne` materialize Go values from a Rust page view before releasing it. `FetchPage` returns the full wire bytes as a Go-owned slice. Both paths reject results that exceed their limits.

Native failures return a `*fury.StatusError`. Its `Code` distinguishes a database failure, an invalid projected schema and an invalid request such as exceeding the result limit.

`FetchOne` rejects a second row. `FetchAll` and `FetchPage` accept 0 through 100,000 rows with a shared cap of 100,000 fields and 16 MiB. Zero permits only an empty result. Empty results cannot validate the SQL projection. For a matching row, missing or incompatible columns including mistyped NULL produce code 2. Duplicate selected aliases, cardinality and limit violations produce code 1. Errors return the zero value or nil without a prefix. Use a typed nil pointer for SQL NULL. Untyped nil and collections fail locally. A SQL uint64 must fit in int64. [Projection tests and versions](../docs/readiness/evidence/3B.md)

The current API covers scalar records and scalar pages. Collection types, encoded-field edits and additional database bindings are listed in the [binding contract](../ARCHITECTURE.md#binding-contract).
