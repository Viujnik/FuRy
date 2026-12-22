package main

import (
	"fmt"
	"log"
	"slices"

	fury "github.com/Viujnik/FuRy/fury-go"
)

type User struct {
	ID          int64
	DisplayName string
}

func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}

func run() error {
	codec, err := fury.New[User]()
	if err != nil {
		return err
	}
	defer codec.Close()
	want := []User{
		{ID: 9007199254740993, DisplayName: "Ada"},
		{ID: 9007199254740994, DisplayName: "Лин"},
	}
	encoded, err := codec.EncodePage(want)
	if err != nil {
		return err
	}
	users, err := codec.DecodePage(encoded, len(want))
	if err != nil {
		return err
	}
	if !slices.Equal(users, want) {
		return fmt.Errorf("unexpected users: %v", users)
	}
	fmt.Printf("%d bytes\n", len(encoded))
	for _, user := range users {
		fmt.Printf("%d %s\n", user.ID, user.DisplayName)
	}
	return nil
}
