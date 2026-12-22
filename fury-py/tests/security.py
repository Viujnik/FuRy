from fury import BaseModel


class Limited(BaseModel):
    id: int
    items: list[int]


def rejects(function, *args, **kwargs):
    try:
        function(*args, **kwargs)
    except (ValueError, TypeError, OverflowError):
        return
    raise AssertionError("accepted input beyond the contract")


if __name__ == "__main__":
    row = Limited(id=1, items=[1, 2])
    rejects(Limited.from_bytes, row.to_bytes()[:-1])
    rejects(Limited.from_bytes, bytes(16 * 1024 * 1024 + 1))
    rejects(Limited.from_bytes, b"\x06\0\0\0F\x03")
    rejects(Limited, id=1, items=[0] * 100_001)
    rejects(Limited, id=1, items=[0], unexpected=None)
    rejects(Limited, id=1)
