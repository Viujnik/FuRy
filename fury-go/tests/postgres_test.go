//go:build postgres

package fury_test

import (
	"errors"
	"fmt"
	"os"
	"sync"
	"testing"
	"time"

	fury "github.com/Viujnik/FuRy/fury-go"
)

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
