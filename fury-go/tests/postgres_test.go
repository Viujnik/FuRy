//go:build postgres

package fury_test

import (
	"fmt"
	"os"
	"sync"
	"testing"

	fury "github.com/Viujnik/FuRy/fury-go"
)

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
