#[path = "../../../fury-ffi/tests/support/mod.rs"]
mod support;

use fury_postgres_ffi::*;
use std::ptr;
use support::*;

#[test]
#[ignore = "requires a disposable PostgreSQL cluster"]
fn native_postgres_uses_the_same_schema_and_binds_parameters() {
    let url = std::env::var("FURY_TEST_DATABASE_URL").expect("disposable database required");
    let mut db = ptr::null_mut();
    // SAFETY: the temporary URL remains valid during connection.
    assert_eq!(
        unsafe { fury_pg_connect(bytes(url.as_bytes()), 2, &mut db) },
        FURY_OK
    );
    let id = 9_007_199_254_740_993;
    let name = "O'Reilly – Кирилл";
    let params = [
        FurySqlArg {
            kind: FURY_I64,
            cell: present(id),
        },
        FurySqlArg {
            kind: FURY_STRING,
            cell: FuryCell {
                bytes: bytes(name.as_bytes()),
                ..present(0)
            },
        },
    ];
    let schema = Schema::new(&[
        field(b"id", FURY_I64, false),
        field(b"name", FURY_STRING, false),
    ]);
    let query = bytes(b"SELECT $2::text AS name, $1::bigint AS id");
    let mut output = FuryBuffer::default();
    // SAFETY: all descriptors borrow data that lives for the duration of the call.
    let status = unsafe {
        fury_pg_fetch_page(
            db,
            schema.0,
            query,
            params.as_ptr(),
            params.len(),
            1,
            &mut output,
        )
    };
    assert_eq!(status, FURY_OK);
    let output = Buffer(output);
    let from_memory = schema.encode(&[params[0].cell, params[1].cell], 1);
    assert_eq!(output.as_slice(), from_memory.as_slice());
    let page = schema.decode(output.as_slice(), 1);
    let (rows, _, cells, input) = page.view();
    assert_eq!(rows, 1);
    assert_eq!(cells[0].bits[0], id);
    assert_eq!(
        &input[cells[1].offset..cells[1].offset + cells[1].len],
        name.as_bytes()
    );
    let mut result = ptr::null_mut();
    // SAFETY: the inputs are live and the output slot holds no handle.
    let status = unsafe {
        fury_pg_fetch_rows(
            db,
            schema.0,
            query,
            params.as_ptr(),
            params.len(),
            1,
            &mut result,
        )
    };
    assert_eq!(status, FURY_OK);
    let result = Page(result);
    let mut empty = ptr::dangling_mut();
    // SAFETY: the sentinel is never dereferenced and the output slot is writable.
    let status = unsafe {
        fury_pg_fetch_rows(
            db,
            schema.0,
            query,
            params.as_ptr(),
            params.len(),
            0,
            &mut empty,
        )
    };
    assert_eq!(status, FURY_INVALID_ARGUMENT);
    assert!(empty.is_null());
    // SAFETY: the same empty output slot remains writable.
    let status = unsafe {
        fury_pg_fetch_rows(
            db,
            schema.0,
            query,
            params.as_ptr(),
            params.len(),
            usize::MAX,
            &mut empty,
        )
    };
    assert_eq!(status, FURY_INVALID_ARGUMENT);
    assert!(empty.is_null());

    for (sql, expected) in [
        ("SELECT 1::bigint AS id", FURY_INVALID_SCHEMA),
        ("SELECT 1 / 0 AS id, '' AS name", FURY_DATABASE_ERROR),
    ] {
        // SAFETY: the SQL and output slot remain live. There are no arguments.
        let status = unsafe {
            fury_pg_fetch_rows(
                db,
                schema.0,
                bytes(sql.as_bytes()),
                ptr::null(),
                0,
                1,
                &mut empty,
            )
        };
        assert_eq!(status, expected);
        assert!(empty.is_null());
    }

    let nulls = Schema::new(&[
        field(b"kind", FURY_STRING, false),
        field(b"missing", FURY_BOOL, false),
    ]);
    for (kind, expected, query) in [
        (
            FURY_STRING,
            "text",
            "SELECT pg_typeof($1)::text AS kind, 'Ada'::text IS DISTINCT FROM $1 AS missing",
        ),
        (
            FURY_BOOL,
            "boolean",
            "SELECT pg_typeof($1)::text AS kind, true IS DISTINCT FROM $1 AS missing",
        ),
        (
            FURY_UUID,
            "uuid",
            "SELECT pg_typeof($1)::text AS kind, '00000000-0000-0000-0000-000000000000'::uuid IS DISTINCT FROM $1 AS missing",
        ),
    ] {
        let arg = FurySqlArg {
            kind,
            cell: FuryCell {
                state: FURY_NULL,
                ..Default::default()
            },
        };
        let mut output = FuryBuffer::default();
        // SAFETY: the typed argument and result slot remain live for the call.
        let status = unsafe {
            fury_pg_fetch_page(
                db,
                nulls.0,
                bytes(query.as_bytes()),
                &arg,
                1,
                1,
                &mut output,
            )
        };
        assert_eq!(status, FURY_OK);
        let output = Buffer(output);
        let page = nulls.decode(output.as_slice(), 1);
        let (_, _, cells, input) = page.view();
        assert_eq!(
            &input[cells[0].offset..cells[0].offset + cells[0].len],
            expected.as_bytes()
        );
        assert_eq!(cells[1].bits[0], 1);
    }
    let mut affected = 0;
    // SAFETY: the test owns the connection and a writable counter.
    let status = unsafe {
        fury_pg_execute(
            db,
            bytes(b"CREATE TEMP TABLE fury_ffi_test (id bigint)"),
            ptr::null(),
            0,
            &mut affected,
        )
    };
    assert_eq!(status, FURY_OK);
    assert_eq!(affected, 0);
    // SAFETY: all operations using this handle have returned.
    unsafe { fury_pg_free(db) };
    drop(schema);
    let (rows, columns, cells, input) = result.view();
    assert_eq!((rows, columns), (1, 2));
    assert_eq!(input, output.as_slice());
    assert_eq!(cells[0].bits[0], id);
    assert_eq!(
        &input[cells[1].offset..cells[1].offset + cells[1].len],
        name.as_bytes()
    );
}
