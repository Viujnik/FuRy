from __future__ import annotations

from datetime import date, datetime
from pathlib import Path
from typing import Annotated
from uuid import UUID

from fury import BaseModel


class Driver(BaseModel):
    id: int
    display_name: str
    attempts: list[dict[str, int]]
    registered: date
    started: datetime
    handle: UUID
    data: bytes
    maximum: Annotated[int, "UInt64"]
    note: str | None


class Record(BaseModel):
    id: int


class Defaults(BaseModel):
    id: int = 42
    names: list[str] = []
    note: str | None


class ExtendsDefaults(Defaults):
    count: int = 1


def check_construction_and_assignment():
    try:
        Record()
    except ValueError as error:
        assert "Missing field 'id'" in str(error)
    else:
        raise AssertionError("an incomplete model was constructed")

    row = ExtendsDefaults(id=7)
    assert Defaults.id == 42
    assert (row.id, row.names, row.note, row.count) == (7, [], None, 1)
    row.id = 13
    row.names = ["Анна"]
    decoded = ExtendsDefaults.from_bytes(row.to_bytes())
    assert (decoded.id, decoded.names, decoded.count) == (13, ["Анна"], 1)
    assert Defaults().names == []
    before = row.to_bytes()
    try:
        row.id = None
    except TypeError:
        assert row.to_bytes() == before and row.id == 13
    else:
        raise AssertionError("assignment accepted null in a required field")
    row.update_field("id", 21)
    assert row.id == 21

    class FuryBaseModel(BaseModel):
        note: str | None

    assert FuryBaseModel().note is None
    sparse = FuryBaseModel.from_bytes(b"\x06\0\0\0F\x03")
    assert sparse.note is None and sparse.to_bytes() == b"\x06\0\0\0F\x03"
    try:
        class Invalid(BaseModel):
            to_bytes: int = 1
    except ValueError as error:
        assert "Reserved" in str(error)
    else:
        raise AssertionError("a field shadowed a method of BaseModel")


def check_slotted_fields():
    class SlottedRecord(BaseModel):
        __slots__ = ("id", "note")

        id: int
        note: str | None
        count: int = 2

    class SlottedDriver(SlottedRecord):
        __slots__ = ("name",)

        name: str

    try:
        SlottedDriver(name="Анна")
    except ValueError as error:
        assert "Missing field 'id'" in str(error)
    else:
        raise AssertionError("a Python slot supplied a default for a required field")

    row = SlottedDriver(id=7, name="Анна")
    assert not hasattr(row, "__dict__")
    assert (row.id, row.name, row.count, row.note) == (7, "Анна", 2, None)
    row.id = 13
    row.update_field("note", "готово")

    decoded = SlottedDriver.from_bytes(row.to_bytes())
    assert (decoded.id, decoded.name, decoded.count, decoded.note) == (13, "Анна", 2, "готово")
    decoded.name = "Лин"
    assert SlottedDriver.from_bytes(decoded.to_bytes()).name == "Лин"


def main():
    check_construction_and_assignment()
    check_slotted_fields()
    fields = dict(
        id=9_007_199_254_740_993, display_name="Лин", attempts=[{"last": -1}, {}],
        registered=date(1969, 12, 31), started=datetime(1969, 12, 31, 23, 59, 59, 999_998),
        handle=UUID("a1000000-0000-0000-0000-00000000000e"), data=b"\x00\xff",
        maximum=2**64 - 1,
    )
    row = Driver(**fields)
    assert row.note is None
    decoded = Driver.from_bytes(row.to_bytes())
    for name, value in fields.items():
        assert getattr(decoded, name) == value

    decoded.update_field("id", 17)
    assert decoded.id == 17
    assert Driver.from_bytes(decoded.to_bytes()).display_name == "Лин"
    old = decoded.to_bytes()
    for invalid in (None, True, 2**64):
        try:
            decoded.update_field("id", invalid)
        except (TypeError, OverflowError):
            pass
        else:
            raise AssertionError("accepted invalid edit")
        assert decoded.to_bytes() == old

    root = Path(__file__).resolve().parents[2]
    old = (root / "fury-core/tests/fixtures/v2-id42.fury").read_bytes()
    assert Record(id=42).to_bytes() == bytes([11, 0, 0, 0, ord("F"), 3, 2, ord("i"), ord("d"), 1, 86])
    record = Record.from_bytes(old)
    assert record.id == 42 and record.to_bytes() == old
    record.update_field("id", 43)
    assert record.id == 43 and record.to_bytes()[5] == 3


if __name__ == "__main__":
    main()
