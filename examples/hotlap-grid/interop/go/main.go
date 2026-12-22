package main

import (
	"fmt"
	"io"
	"log"
	"math"
	"os"

	fury "github.com/Viujnik/FuRy/fury-go"
)

type ExchangeLap struct {
	ID    int64
	Pilot string
	Note  *string
}

func relay() error {
	const maxInput = 65536
	data, err := io.ReadAll(io.LimitReader(os.Stdin, maxInput+1))
	if err != nil {
		return err
	}
	if len(data) > maxInput {
		return fmt.Errorf("FuRy input exceeds %d bytes", maxInput)
	}
	codec, err := fury.New[ExchangeLap]()
	if err != nil {
		return err
	}
	defer codec.Close()
	lap, err := codec.Decode(data)
	if err != nil {
		return err
	}
	if lap.ID == math.MaxInt64 {
		return fmt.Errorf("FuRy id cannot be incremented")
	}
	lap.ID++
	lap.Pilot += " → Go"
	output, err := codec.Encode(lap)
	if err != nil {
		return err
	}
	_, err = os.Stdout.Write(output)
	return err
}

func main() {
	if err := relay(); err != nil {
		log.Fatal(err)
	}
}
