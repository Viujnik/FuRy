import assert from 'node:assert/strict';
import test from 'node:test';
import { median, splitFuryFrames } from '../benches/page/harness.mjs';
import { comparePairs } from '../benches/page/compare.mjs';
import { flatBuffersCodec } from '../benches/page/flatbuffers.mjs';

const frame = () => Uint8Array.of(6, 0, 0, 0, 70, 3);

test('split consumes complete ordered frames at a nonzero source offset', () => {
  const bytes = Uint8Array.from([0, ...frame(), ...frame(), 0]).subarray(1, 13);
  const frames = splitFuryFrames(bytes);
  assert.deepEqual(frames, [frame(), frame()]);
  assert.equal(frames[1].byteOffset, bytes.byteOffset + 6);
  assert.equal(frames[1].buffer, bytes.buffer);
});

test('split rejects truncated frames and incorrect headers', () => {
  const full = frame();
  for (let i = 1; i < full.length; i++) assert.throws(() => splitFuryFrames(full.subarray(0, i)));
  for (const index of [0, 4, 5]) {
    const changed = frame();
    changed[index] = 0;
    assert.throws(() => splitFuryFrames(changed));
  }
});

test('paired comparison flags a consistent slowdown beyond observed noise', () => {
  const baseline = [1, 1.002, 1.003, 1.004, 1.005, 1.006, 1.007, 1.008];
  const slower = baseline.map((value) => value * 1.1);
  const report = comparePairs(baseline, slower, 3);
  assert.equal(report.pairs_over_noise, 8);
  assert.equal(report.one_sided_p, 1 / 256);
  assert.ok(report.flagged && Math.abs(report.paired_median_change_pct - 10) < 1e-8);
});

test('observed jitter and mixed signs stay below the regression gate', () => {
  const base = [1, 2, 1, 2, 1, 2, 1, 2];
  const tiny = base.map((value) => value * 1.01);
  assert.equal(comparePairs(base, tiny, 3).flagged, false);
  assert.equal(comparePairs(base, [...base].reverse(), 3).flagged, false);
});

test('reject mismatched sample sizes and non-finite metrics', () => {
  assert.throws(() => comparePairs([1, 1], [1], 3));
  assert.throws(() => comparePairs([0], [1], 3));
  assert.throws(() => comparePairs([1], [NaN], 3));
  assert.equal(median([4, 1, 2, 3]), 2.5);
});

test('FlatBuffers preserves ordered wide rows, Unicode, integers and binary nulls', () => {
  const first = {
    id: 2 ** 32, username: 'ride_🚲', is_active: false, bio: null,
    email: 'rider@example.com', display_name: '', reputation: -(2 ** 32), flags: 0,
    external_id: '00112233-4455-6677-8899-aabbccddeeff',
    created_at: '2024-01-01T00:00:00.123456', updated_at: '2024-06-01T00:00:00.234567',
    avatar: Uint8Array.of(0, 255),
  };
  const rows = [
    first,
    { ...first, id: first.id + 1, display_name: null, is_active: true, avatar: Uint8Array.of() },
    { ...first, id: first.id + 2, avatar: null },
  ];
  const codec = flatBuffersCodec(Object.keys(first));
  const encoded = codec.encode(rows);
  const bytes = Buffer.concat([Buffer.of(0), encoded]).subarray(1);
  const page = codec.open(bytes);
  assert.deepEqual(codec.reader(page)(1), [rows[1].id, first.username, true]);
  const decoded = codec.materialize(page);
  assert.deepEqual(decoded, rows);
  for (const row of decoded) row.username = 'updated ✓';
  assert.deepEqual(codec.materialize(codec.open(codec.encode(decoded, encoded.length))),
    rows.map((row) => ({ ...row, username: 'updated ✓' })));
});
