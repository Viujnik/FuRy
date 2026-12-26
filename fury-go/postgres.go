//go:build postgres

package fury

/*
#cgo LDFLAGS: -lfury_postgres_ffi
#include <fury/postgres_abi.h>
*/
import "C"

import (
	"fmt"
	"reflect"
	"runtime"
	"sync"
	"unsafe"
)

// Postgres is a native PostgreSQL pool. Calls block until Rust finishes.
type Postgres struct {
	mu   sync.RWMutex
	pool *C.FuryPostgres
}

// ConnectPostgres opens a pool. Zero maxConnections selects the driver default.
func ConnectPostgres(url string, maxConnections uint32) (*Postgres, error) {
	return connectPostgres(url, maxConnections, nil)
}

// ConnectPostgresTimed bounds pool acquisition and statement execution separately in ms.
func ConnectPostgresTimed(url string, maxConnections, acquireMS, statementMS uint32) (*Postgres, error) {
	return connectPostgres(url, maxConnections, &[2]uint32{acquireMS, statementMS})
}

func connectPostgres(url string, maxConnections uint32, timeouts *[2]uint32) (*Postgres, error) {
	if err := requireABI(); err != nil {
		return nil, err
	}
	var pins runtime.Pinner
	defer pins.Unpin()
	db := &Postgres{}
	input := textSlice(&pins, url)
	var status C.FuryStatus
	if timeouts == nil {
		status = C.fury_pg_connect(input, C.uint32_t(maxConnections), &db.pool)
	} else {
		status = C.fury_pg_connect_timed(input, C.uint32_t(maxConnections),
			C.uint32_t(timeouts[0]), C.uint32_t(timeouts[1]), &db.pool)
	}
	if err := check("connect", status); err != nil {
		return nil, err
	}
	return db, nil
}

func (db *Postgres) Close() {
	db.mu.Lock()
	defer db.mu.Unlock()
	if db.pool != nil {
		C.fury_pg_free(db.pool)
		db.pool = nil
	}
}

func (db *Postgres) Execute(query string, values ...any) (uint64, error) {
	db.mu.RLock()
	defer db.mu.RUnlock()
	if db.pool == nil {
		return 0, fmt.Errorf("FuRy PostgreSQL pool is closed")
	}
	var pins runtime.Pinner
	defer pins.Unpin()
	args, err := sqlArgs(&pins, values)
	if err != nil {
		return 0, err
	}
	var affected C.uint64_t
	status := C.fury_pg_execute(db.pool, textSlice(&pins, query), unsafe.SliceData(args),
		C.size_t(len(args)), &affected)
	return uint64(affected), check("execute", status)
}

// FetchPage returns a Go-owned copy of a bounded page in query order.
func (m *Model[T]) FetchPage(db *Postgres, query string, maxRows int, values ...any) ([]byte, error) {
	var result C.FuryBuffer
	err := m.queryPage(db, query, maxRows, values, func(sql C.FurySlice, args []C.FurySqlArg) C.FuryStatus {
		return C.fury_pg_fetch_page(db.pool, m.schema, sql, unsafe.SliceData(args),
			C.size_t(len(args)), C.size_t(maxRows), &result)
	})
	if err != nil {
		return nil, err
	}
	defer C.fury_buffer_free(result)
	return C.GoBytes(unsafe.Pointer(result.data), C.int(result.len)), nil
}

// FetchAll returns typed rows that own their data. It fails if the result
// exceeds a row, cell, or byte limit.
func (m *Model[T]) FetchAll(db *Postgres, query string, maxRows int, values ...any) ([]T, error) {
	var page *C.FuryPage
	err := m.queryPage(db, query, maxRows, values, func(sql C.FurySlice, args []C.FurySqlArg) C.FuryStatus {
		return C.fury_pg_fetch_rows(db.pool, m.schema, sql, unsafe.SliceData(args),
			C.size_t(len(args)), C.size_t(maxRows), &page)
	})
	if err != nil {
		return nil, err
	}
	return m.materializePage(page)
}

func (m *Model[T]) queryPage(db *Postgres, query string, maxRows int, values []any,
	fetch func(C.FurySlice, []C.FurySqlArg) C.FuryStatus) error {
	m.mu.RLock()
	defer m.mu.RUnlock()
	db.mu.RLock()
	defer db.mu.RUnlock()
	if m.schema == nil || db.pool == nil {
		return fmt.Errorf("FuRy model or PostgreSQL pool is closed")
	}
	if maxRows < 0 || maxRows > maxCells {
		return &StatusError{Operation: "fetch page (row limit)", Code: C.FURY_INVALID_ARGUMENT}
	}
	var pins runtime.Pinner
	defer pins.Unpin()
	args, err := sqlArgs(&pins, values)
	if err != nil {
		return err
	}
	return check("fetch page", fetch(textSlice(&pins, query), args))
}

// FetchOne requires exactly one row.
func (m *Model[T]) FetchOne(db *Postgres, query string, values ...any) (T, error) {
	var zero T
	rows, err := m.FetchAll(db, query, 1, values...)
	if err != nil {
		return zero, err
	}
	if len(rows) != 1 {
		return zero, &StatusError{Operation: "fetch one (query requires exactly one row)", Code: C.FURY_INVALID_ARGUMENT}
	}
	return rows[0], nil
}

func sqlArgs(pins *runtime.Pinner, values []any) ([]C.FurySqlArg, error) {
	if len(values) > 65535 {
		return nil, fmt.Errorf("too many PostgreSQL parameters")
	}
	args := make([]C.FurySqlArg, len(values))
	remaining := maxBytes
	for index, argument := range values {
		value := reflect.ValueOf(argument)
		if !value.IsValid() {
			return nil, fmt.Errorf("PostgreSQL parameter %d needs a type for null", index+1)
		}
		typ := value.Type()
		if typ.Kind() == reflect.Ptr {
			typ = typ.Elem()
		}
		kind := scalarKind(typ)
		if kind == 0 {
			return nil, fmt.Errorf("unsupported PostgreSQL parameter %d type %v", index+1, typ)
		}
		cell, err := encodeCell(pins, kind, value, &remaining)
		if err != nil {
			return nil, err
		}
		args[index] = C.FurySqlArg{kind: kind, cell: cell}
	}
	return args, nil
}
