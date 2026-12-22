import { Builder, ByteBuffer } from 'flatbuffers';
import { BenchPage } from './generated/bench-page.js';
import { BenchUser } from './generated/bench-user.js';

const compactFields = ['id', 'username', 'is_active', 'bio'];
const wideFields = [...compactFields, 'email', 'display_name', 'reputation', 'flags',
  'external_id', 'created_at', 'updated_at', 'avatar'];

// The two fixture profiles normalize UUIDs and timestamps as strings. The
// wide profile encodes avatar as native binary, including empty vectors.
export function flatBuffersCodec(fields) {
  const wide = fields.length === wideFields.length;
  const expected = wide ? wideFields : compactFields;
  const names = new Set(fields);
  if (fields.length !== expected.length || !expected.every((field) => names.has(field))) {
    throw new Error('Unsupported FlatBuffers benchmark fixture profile');
  }

  const open = (bytes) => BenchPage.getRootAsBenchPage(new ByteBuffer(bytes));
  const materialize = (page) => {
    const rows = new Array(page.rowsLength());
    const cursor = new BenchUser();
    for (let i = 0; i < rows.length; i++) {
      const source = page.rows(i, cursor);
      const row = {
        id: Number(source.id()), username: source.username(),
        is_active: source.isActive(), bio: source.bio(),
      };
      if (wide) {
        row.email = source.email();
        row.display_name = source.displayName();
        row.reputation = Number(source.reputation());
        row.flags = Number(source.flags());
        row.external_id = source.externalId();
        row.created_at = source.createdAt();
        row.updated_at = source.updatedAt();
        row.avatar = source.avatarArray();
      }
      rows[i] = row;
    }
    return rows;
  };
  const encode = (rows, initialSize = 1024) => {
    const builder = new Builder(initialSize);
    const offsets = rows.map((row) => {
      const avatar = typeof row.avatar === 'string' ? Buffer.from(row.avatar, 'base64') : row.avatar;
      return BenchUser.createBenchUser(builder, BigInt(row.id),
        builder.createString(row.username), row.is_active, builder.createString(row.bio),
        builder.createString(row.email), builder.createString(row.display_name),
        BigInt(row.reputation ?? 0), BigInt(row.flags ?? 0), builder.createString(row.external_id),
        builder.createString(row.created_at), builder.createString(row.updated_at),
        builder.createByteVector(avatar));
    });
    const root = BenchPage.createBenchPage(builder, BenchPage.createRowsVector(builder, offsets));
    BenchPage.finishBenchPageBuffer(builder, root);
    return builder.asUint8Array();
  };
  const reader = (page) => {
    const cursor = new BenchUser();
    return (index) => {
      const row = page.rows(index, cursor);
      return [Number(row.id()), row.username(), row.isActive()];
    };
  };
  return { encode, materialize, open, reader };
}
