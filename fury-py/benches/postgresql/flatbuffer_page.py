"""FlatBuffers baseline for the same wide query used by the other codecs."""

from flatbuffers import Builder

from generated import bench_user_generated as wire


def encode(rows: list[dict]) -> bytes:
    builder = Builder(1024)
    offsets = []
    for row in rows:
        text = {
            field: builder.CreateString(row[field])
            for field in ("username", "email", "display_name", "bio")
            if row[field] is not None
        }
        external_id = builder.CreateString(str(row["external_id"]))
        created_at = builder.CreateString(row["created_at"].isoformat())
        updated_at = builder.CreateString(row["updated_at"].isoformat())
        avatar = builder.CreateByteVector(row["avatar"]) if row["avatar"] is not None else 0
        wire.BenchUserStart(builder)
        wire.BenchUserAddId(builder, row["id"])
        wire.BenchUserAddUsername(builder, text["username"])
        wire.BenchUserAddEmail(builder, text["email"])
        wire.BenchUserAddDisplayName(builder, text.get("display_name", 0))
        wire.BenchUserAddBio(builder, text.get("bio", 0))
        wire.BenchUserAddIsActive(builder, row["is_active"])
        wire.BenchUserAddReputation(builder, row["reputation"])
        wire.BenchUserAddFlags(builder, row["flags"])
        wire.BenchUserAddExternalId(builder, external_id)
        wire.BenchUserAddCreatedAt(builder, created_at)
        wire.BenchUserAddUpdatedAt(builder, updated_at)
        wire.BenchUserAddAvatar(builder, avatar)
        offsets.append(wire.BenchUserEnd(builder))
    wire.BenchPageStartRowsVector(builder, len(offsets))
    for offset in reversed(offsets):
        builder.PrependUOffsetTRelative(offset)
    vector = builder.EndVector()
    wire.BenchPageStart(builder)
    wire.BenchPageAddRows(builder, vector)
    builder.Finish(wire.BenchPageEnd(builder))
    return bytes(builder.Output())


def verify(data: bytes, rows: list[dict]) -> None:
    """Round-trip every projected field before timing encoder output."""
    page = wire.BenchPage.GetRootAs(data)
    assert page.RowsLength() == len(rows)
    for index, expected in enumerate(rows):
        row = page.Rows(index)
        assert row.Id() == expected["id"]
        assert row.Username() == expected["username"].encode()
        assert row.Email() == expected["email"].encode()
        for field, raw in (("display_name", row.DisplayName()), ("bio", row.Bio())):
            assert (None if raw is None else raw.decode()) == expected[field]
        assert row.IsActive() == expected["is_active"]
        assert row.Reputation() == expected["reputation"]
        assert row.Flags() == expected["flags"]
        assert row.ExternalId().decode() == str(expected["external_id"])
        assert row.CreatedAt().decode() == expected["created_at"].isoformat()
        assert row.UpdatedAt().decode() == expected["updated_at"].isoformat()
        avatar = None if row.AvatarIsNone() else bytes(row.Avatar(i) for i in range(row.AvatarLength()))
        assert avatar == expected["avatar"]
