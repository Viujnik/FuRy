//go:build postgres

package fury_test

import (
	"bytes"
	"errors"
	"fmt"
	"os"
	"sync"
	"testing"
	"time"

	fury "github.com/Viujnik/FuRy/fury-go"
)

func TestPostgresProjectionContract(t *testing.T) {
	url := os.Getenv("FURY_TEST_DATABASE_URL")
	if url == "" {
		t.Skip("requires a disposable PostgreSQL server")
	}
	db, err := fury.ConnectPostgres(url, 1)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	type scalar struct{ N *int64 }
	model, err := fury.New[scalar]()
	if err != nil {
		t.Fatal(err)
	}
	defer model.Close()
	requireStatus := func(err error, code uint32) {
		t.Helper()
		var status *fury.StatusError
		if !errors.As(err, &status) || status.Code != code {
			t.Fatalf("expected status %d, got %v", code, err)
		}
	}
	for _, projection := range []struct {
		sql  string
		code uint32
	}{
		{"1::bigint AS other", 2},
		{"1::bigint AS n, 2::bigint AS n", 1},
		{"'wrong'::text AS n", 2},
		{"NULL::text AS n", 2},
	} {
		sql := "SELECT " + projection.sql + " WHERE $1"
		rows, err := model.FetchAll(db, sql, 0, false)
		if err != nil || len(rows) != 0 {
			t.Fatal(rows, err)
		}
		page, err := model.FetchPage(db, sql, 0, false)
		if err != nil || len(page) != 0 {
			t.Fatal(page, err)
		}
		_, err = model.FetchOne(db, sql, false)
		requireStatus(err, 1)
		one, err := model.FetchOne(db, sql, true)
		requireStatus(err, projection.code)
		rows, err = model.FetchAll(db, sql, 1, true)
		requireStatus(err, projection.code)
		page, err = model.FetchPage(db, sql, 1, true)
		requireStatus(err, projection.code)
		if one.N != nil || rows != nil || page != nil {
			t.Fatal("partial output")
		}
	}
	const sql = "SELECT $1 AS n"
	for _, bad := range []uint64{1 << 63, ^uint64(0)} {
		_, err := model.FetchOne(db, sql, bad)
		requireStatus(err, 1)
	}
	for _, invalid := range []any{nil, []int{1}} {
		if count, err := db.Execute(sql, invalid); err == nil || count != 0 {
			t.Fatal("invalid argument accepted")
		}
	}
	for _, value := range []any{int64(42), int32(7), (*int64)(nil), uint64(1<<63 - 1)} {
		row, err := model.FetchOne(db, sql, value)
		if err != nil {
			t.Fatal(err)
		}
		switch v := value.(type) {
		case int64:
			if *row.N != v {
				t.Fatal(row)
			}
		case int32:
			if *row.N != int64(v) {
				t.Fatal(row)
			}
		case uint64:
			if *row.N != int64(v) {
				t.Fatal(row)
			}
		default:
			if row.N != nil {
				t.Fatal(row)
			}
		}
	}
	for _, limit := range []int{-1, 0, 100001} {
		_, err := model.FetchPage(db, "SELECT 1 AS n", limit)
		requireStatus(err, 1)
	}
	if _, err := db.Execute("CREATE TEMP SEQUENCE dispatch"); err != nil {
		t.Fatal(err)
	}
	const next = "SELECT nextval('dispatch') AS n"
	one, err := model.FetchOne(db, next)
	if err != nil || *one.N != 1 {
		t.Fatal(one, err)
	}
	many, err := model.FetchAll(db, next, 1)
	if err != nil || len(many) != 1 || *many[0].N != 2 {
		t.Fatal(many, err)
	}
	if _, err := model.FetchPage(db, next, 1); err != nil {
		t.Fatal(err)
	}
	if count, err := db.Execute(next); err != nil || count != 1 {
		t.Fatal(count, err)
	}
	last, err := model.FetchOne(db, "SELECT last_value AS n FROM dispatch")
	if err != nil || *last.N != 4 {
		t.Fatal(last, err)
	}
	if count, err := db.Execute("CREATE TEMP TABLE counts (id bigint)"); err != nil || count != 0 {
		t.Fatal(count, err)
	}
	if count, err := db.Execute("INSERT INTO counts VALUES (1), (2)"); err != nil || count != 2 {
		t.Fatal(count, err)
	}
	const two = "SELECT id AS n FROM counts ORDER BY id"
	_, err = model.FetchOne(db, two)
	requireStatus(err, 1)
	rows, err := model.FetchAll(db, two, 2)
	if err != nil || len(rows) != 2 || *rows[0].N != 1 || *rows[1].N != 2 {
		t.Fatal(rows, err)
	}
	page, err := model.FetchPage(db, two, 2)
	if err != nil {
		t.Fatal(err)
	}
	encoded, err := model.EncodePage(rows)
	if err != nil || !bytes.Equal(encoded, page) {
		t.Fatal("page mismatch", err)
	}
	if count, err := db.Execute("DELETE FROM counts WHERE false"); err != nil || count != 0 {
		t.Fatal(count, err)
	}
	db.Close()
	if *rows[0].N != 1 || *rows[1].N != 2 || !bytes.Equal(encoded, page) {
		t.Fatal("returned data changed after shutdown")
	}
}

func TestTimedPostgresShutdown(t *testing.T) {
	url := os.Getenv("FURY_TEST_DATABASE_URL")
	if url == "" {
		t.Skip("requires a disposable PostgreSQL server")
	}
	for _, bad := range []uint32{0, 2147483648} {
		var status *fury.StatusError
		if db, err := fury.ConnectPostgresTimed(url, 1, bad, 250); db != nil || !errors.As(err, &status) || status.Code != 1 {
			t.Fatal("invalid configuration accepted")
		}
	}
	db, err := fury.ConnectPostgresTimed(url, 1, 100, 500)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	observer, err := fury.ConnectPostgres(url, 1)
	if err != nil {
		t.Fatal(err)
	}
	defer observer.Close()
	done := make(chan error, 1)
	go func() {
		_, err := db.Execute("SELECT pg_sleep(2) /* fury_go_close */")
		done <- err
	}()
	deadline := time.Now().Add(5 * time.Second)
	for {
		count, err := observer.Execute("SELECT 1 FROM pg_stat_activity WHERE state = 'active' AND query = $1", "SELECT pg_sleep(2) /* fury_go_close */")
		if err != nil {
			t.Fatal(err)
		}
		if count == 1 {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("missing active query")
		}
		time.Sleep(time.Millisecond)
	}
	var status *fury.StatusError
	if _, err := db.Execute("SELECT 1"); !errors.As(err, &status) || status.Code != 4 {
		t.Fatalf("acquisition: %v", err)
	}
	db.Close()
	if err := <-done; !errors.As(err, &status) || status.Code != 4 {
		t.Fatalf("statement: %v", err)
	}
	db.Close()
	if _, err := db.Execute("SELECT 1"); err == nil {
		t.Fatal("closed pool accepted query")
	}
}

func TestConcurrentPostgresPageOwnership(t *testing.T) {
	url := os.Getenv("FURY_TEST_DATABASE_URL")
	if url == "" {
		t.Skip("requires a disposable PostgreSQL server")
	}
	type result struct {
		ID   int64
		Name string
	}
	codec, err := fury.New[result]()
	if err != nil {
		t.Fatal(err)
	}
	defer codec.Close()
	db, err := fury.ConnectPostgres(url, 4)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()

	const rows = 32
	const query = "SELECT $1::bigint + n AS id, $2 AS name FROM generate_series(0, 31) n ORDER BY n"
	start := make(chan struct{})
	var ready sync.WaitGroup
	for caller := range 8 {
		ready.Add(1)
		go func() {
			defer ready.Done()
			<-start
			base := int64(9007199254740993) + int64(caller)*rows
			name := fmt.Sprintf("Лин %d", caller)
			for range 4 {
				got, err := codec.FetchAll(db, query, rows, base, name)
				if err != nil || len(got) != rows {
					t.Errorf("caller %d got %d rows: %v", caller, len(got), err)
					return
				}
				for i, row := range got {
					if row.ID != base+int64(i) || row.Name != name {
						t.Errorf("caller %d row %d = %+v", caller, i, row)
						return
					}
				}
			}
		}()
	}
	close(start)
	ready.Wait()
}
