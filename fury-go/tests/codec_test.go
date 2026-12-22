package fury_test

import (
	"bytes"
	"math"
	"reflect"
	"sync"
	"testing"

	fury "github.com/Viujnik/FuRy/fury-go"
)

type record struct {
	ID int64
}

func TestStructRoundTrip(t *testing.T) {
	type user struct {
		ID          int64
		DisplayName string
		Points      *int32
		Bitmap      []byte
		Day         fury.Date
		Started     fury.Timestamp
		ExternalID  fury.UUID
		Largest     uint64
		Ignored     []string `fury:"-"`
		hidden      string
	}
	codec, err := fury.New[user]()
	if err != nil {
		t.Fatal(err)
	}
	defer codec.Close()
	score := int32(-12)
	want := []user{
		{ID: 9007199254740993, DisplayName: "Лин", Points: &score, Bitmap: []byte{0, 255},
			Day: -1, Started: -2, ExternalID: fury.UUID{0: 0x12, 15: 0xfe}, Largest: math.MaxUint64},
		{DisplayName: "", Bitmap: []byte{}},
	}
	page, err := codec.EncodePage(want)
	if err != nil {
		t.Fatal(err)
	}
	got, err := codec.DecodePage(page, 2)
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("decode = %#v, %v", got, err)
	}
	clear(page)
	if got[0].DisplayName != want[0].DisplayName || !bytes.Equal(got[0].Bitmap, want[0].Bitmap) {
		t.Fatal("returned values depend on the encoded buffer")
	}
	empty, err := codec.EncodePage(nil)
	if err != nil || len(empty) != 0 {
		t.Fatalf("empty page = %v, %v", empty, err)
	}
}

func TestLegacyAndBoundedDecoding(t *testing.T) {
	codec, err := fury.New[record]()
	if err != nil {
		t.Fatal(err)
	}
	defer codec.Close()
	v2 := []byte{22, 0, 0, 0, 'F', 2, 2, 'i', 'd', 9, 0, 0, 0, 1, 42, 0, 0, 0, 0, 0, 0, 0}
	if value, err := codec.Decode(v2); err != nil || value.ID != 42 {
		t.Fatalf("v2 = %+v, %v", value, err)
	}
	v3 := []byte{11, 0, 0, 0, 'F', 3, 2, 'i', 'd', 1, 86}
	if value, err := codec.Encode(record{ID: 42}); err != nil || !bytes.Equal(value, v3) {
		t.Fatalf("v3 = %v, %v", value, err)
	}
	if _, err := codec.DecodePage(v2, 0); err == nil {
		t.Fatal("accepted a row above the limit")
	}
	if _, err := codec.Decode(v2[:len(v2)-1]); err == nil {
		t.Fatal("accepted a truncated frame")
	}
	if _, err := codec.Decode([]byte{6, 0, 0, 0, 'F', 3}); err == nil {
		t.Fatal("accepted a missing required member")
	}
	if _, err := codec.EncodePage(make([]record, 100_001)); err == nil {
		t.Fatal("accepted an oversized page")
	}
}

func TestModelValidationAndConcurrentReuse(t *testing.T) {
	type unsupported struct{ IDs [][]int }
	type duplicate struct {
		ID  int64
		Key int64 `fury:"id"`
	}
	if codec, err := fury.New[unsupported](); err == nil {
		codec.Close()
		t.Fatal("accepted an unsupported field")
	}
	if codec, err := fury.New[duplicate](); err == nil {
		codec.Close()
		t.Fatal("accepted duplicate field names")
	}
	codec, err := fury.New[record]()
	if err != nil {
		t.Fatal(err)
	}
	var users sync.WaitGroup
	for index := 0; index < 16; index++ {
		users.Add(1)
		go func(id int64) {
			defer users.Done()
			page, err := codec.Encode(record{ID: id})
			if err != nil {
				t.Error(err)
				return
			}
			row, err := codec.Decode(page)
			if err != nil || row.ID != id {
				t.Errorf("reuse = %+v, %v", row, err)
			}
		}(int64(index))
	}
	users.Wait()
	codec.Close()
	codec.Close()
	if _, err := codec.Encode(record{}); err == nil {
		t.Fatal("accepted use after close")
	}
}
