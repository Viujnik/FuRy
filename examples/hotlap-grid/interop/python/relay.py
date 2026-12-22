import sys
from fury import BaseModel


class ExchangeLap(BaseModel):
    id: int
    pilot: str
    note: str | None


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: relay.py [send|receive] [text|null|empty]")
    operation, case = sys.argv[1:]
    notes = {"text": "Повтор", "null": None, "empty": ""}
    if case not in notes:
        raise SystemExit("choose text, null or empty")
    label = notes[case]
    if operation == "send":
        row = ExchangeLap(id=9_007_199_254_740_993, pilot="Лин", note=label)
        sys.stdout.buffer.write(row.to_bytes())
    elif operation == "receive":
        stream = sys.stdin.buffer.read(65_537)
        if len(stream) > 65_536:
            raise SystemExit("invalid frame length")
        row = ExchangeLap.from_bytes(stream)
        assert stream[5] == 3 and row.id == 9_007_199_254_740_995
        assert row.pilot == "Лин → Go → C++" and row.note == label
        print(row.id, row.pilot, repr(row.note), f"{len(stream)} bytes")
    else:
        raise SystemExit("choose send or receive")


if __name__ == "__main__":
    main()
