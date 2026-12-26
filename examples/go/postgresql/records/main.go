//go:build postgres

package main

import (
	"bytes"
	"fmt"
	"log"
	"os"
	"slices"

	fury "github.com/Viujnik/FuRy/fury-go"
)

type User struct {
	ID          int64
	DisplayName string
	Payload     []byte
	Note        *string
}

const query = `SELECT display_name, note, payload, id FROM (VALUES
	(9007199254740993::bigint, 'Ada'::text, decode('', 'hex'), $2),
	(9007199254740994::bigint, 'Лин'::text, decode('00ff', 'hex'), ''::text),
	(9007199254740995::bigint, 'Мира'::text, decode('01', 'hex'), 'Повтор')
) AS users(id, display_name, payload, note) WHERE id >= $1 ORDER BY id`

func equalUser(a, b User) bool {
	if (a.Note == nil) != (b.Note == nil) || a.Note != nil && *a.Note != *b.Note {
		return false
	}
	return a.ID == b.ID && a.DisplayName == b.DisplayName && bytes.Equal(a.Payload, b.Payload)
}

func main() {
	if err := run(os.Getenv("FURY_TEST_DATABASE_URL")); err != nil {
		log.Fatal(err)
	}
}

func run(url string) error {
	if url == "" {
		return fmt.Errorf("set FURY_TEST_DATABASE_URL to a disposable PostgreSQL instance")
	}
	codec, err := fury.New[User]()
	if err != nil {
		return err
	}
	defer codec.Close()
	db, err := fury.ConnectPostgresTimed(url, 1, 2000, 5000)
	if err != nil {
		return err
	}
	defer db.Close()
	if _, err := db.Execute("CREATE TEMP TABLE submitted_laps (id bigint PRIMARY KEY)"); err != nil {
		return err
	}
	const minimumID int64 = 9007199254740993
	var nullNote *string
	affected, err := db.Execute("INSERT INTO submitted_laps VALUES ($1)", minimumID)
	if err != nil {
		return err
	}
	if affected != 1 {
		return fmt.Errorf("unexpected affected rows: %d", affected)
	}
	page, err := codec.FetchPage(db, query, 3, minimumID, nullNote)
	if err != nil {
		return err
	}
	encodedUsers, err := codec.DecodePage(page, 3)
	if err != nil {
		return err
	}
	emptyNote, replayNote := "", "Повтор"
	want := []User{
		{ID: minimumID, DisplayName: "Ada", Payload: []byte{}},
		{ID: minimumID + 1, DisplayName: "Лин", Payload: []byte{0, 255}, Note: &emptyNote},
		{ID: minimumID + 2, DisplayName: "Мира", Payload: []byte{1}, Note: &replayNote},
	}
	users, err := codec.FetchAll(db, query, 3, minimumID, nullNote)
	if err != nil {
		return err
	}
	if !slices.EqualFunc(encodedUsers, users, equalUser) {
		return fmt.Errorf("FetchAll disagrees with decoding FetchPage")
	}
	filtered, err := codec.FetchOne(db, query, minimumID+2, nullNote)
	if err != nil {
		return err
	}
	if !equalUser(filtered, want[2]) {
		return fmt.Errorf("unexpected user: %v", filtered)
	}
	for _, lowerBound := range []int64{minimumID, minimumID + 3} {
		if _, err := codec.FetchOne(db, query, lowerBound, nullNote); err == nil {
			return fmt.Errorf("FetchOne accepted a result with %d as its lower bound", lowerBound)
		}
	}
	if partial, err := codec.FetchAll(db, query, 2, minimumID, nullNote); err == nil || partial != nil {
		return fmt.Errorf("FetchAll returned a partial result after exceeding its bound")
	}
	if partial, err := codec.FetchPage(db, query, 2, minimumID, nullNote); err == nil || partial != nil {
		return fmt.Errorf("FetchPage returned a partial result after exceeding its bound")
	}
	if rows, err := codec.FetchAll(db, query, 100_000, minimumID, nullNote); err != nil || len(rows) != len(want) {
		return fmt.Errorf("FetchAll rejected the maximum row bound: %v", err)
	}
	if _, err := codec.FetchAll(db, query, 100_001, minimumID, nullNote); err == nil {
		return fmt.Errorf("FetchAll accepted an invalid row bound")
	}
	if _, err := codec.FetchPage(db, query, 100_001, minimumID, nullNote); err == nil {
		return fmt.Errorf("FetchPage accepted an invalid row bound")
	}
	if empty, err := codec.FetchAll(db, query, 0, minimumID+3, nullNote); err != nil || len(empty) != 0 {
		return fmt.Errorf("FetchAll did not accept an empty result: %v", err)
	}
	db.Close()
	if !slices.EqualFunc(users, want, equalUser) {
		return fmt.Errorf("unexpected users after the pool closed: %v", users)
	}
	if _, err := codec.FetchAll(db, query, 3, minimumID, nullNote); err == nil {
		return fmt.Errorf("fetch all accepted a closed pool")
	}
	if path := os.Getenv("FURY_TEST_PAGE_OUTPUT"); path != "" {
		if err := os.WriteFile(path, page, 0o600); err != nil {
			return err
		}
	}
	fmt.Printf("%d bytes\n", len(page))
	for _, user := range users {
		fmt.Printf("%d %s\n", user.ID, user.DisplayName)
	}
	return nil
}
