mod support;

use fury_ffi::*;
use std::ptr;
use support::*;

#[test]
fn validates_descriptors_cells_and_declared_lengths() {
    for fields in [
        vec![],
        vec![field(b"id", FURY_I64, false), field(b"id", FURY_U64, true)],
        vec![field(b"\xff", FURY_I16, false)],
        vec![field(b"wrong", u32::MAX, false)],
    ] {
        let mut output = ptr::null_mut();
        // SAFETY: all supplied descriptor storage is valid.
        assert_eq!(
            unsafe { fury_schema_new(bytes(b"Model"), fields.as_ptr(), fields.len(), &mut output) },
            FURY_INVALID_SCHEMA
        );
        assert!(output.is_null());
    }
    let schema = Schema::new(&[field(b"small", FURY_I8, false)]);
    for (cell, rows) in [
        (present(128), 1),
        (present(1), 2),
        (present(1), usize::MAX),
        (FuryCell::default(), 1),
        (
            FuryCell {
                state: FURY_NULL,
                ..Default::default()
            },
            1,
        ),
    ] {
        let mut output = FuryBuffer::default();
        // SAFETY: one input cell is actually present.
        assert_eq!(
            unsafe { fury_encode_page(schema.0, &cell, 1, rows, &mut output) },
            FURY_INVALID_ARGUMENT
        );
        assert!(output.data.is_null() && output.len == 0);
    }
    let text = Schema::new(&[field(b"text", FURY_STRING, true)]);
    for buffer in [vec![0xff], vec![0; (16 << 20) + 1]] {
        let cell = FuryCell {
            bytes: bytes(&buffer),
            ..present(0)
        };
        let mut output = FuryBuffer::default();
        // SAFETY: both the input and output are real allocations.
        assert_eq!(
            unsafe { fury_encode_page(text.0, &cell, 1, 1, &mut output) },
            FURY_INVALID_ARGUMENT
        );
        assert!(output.data.is_null() && output.len == 0);
    }
}

#[test]
fn decode_failures_publish_no_partial_page() {
    let schema = Schema::new(&[field(b"id", FURY_I64, false)]);
    let good = schema.encode(&[present(42)], 1);
    let bytes = good.as_slice();
    let mut cases: Vec<Vec<_>> = (1..bytes.len())
        .map(|size| bytes[..size].to_vec())
        .collect();
    cases.push([bytes, &[1, 2]].concat());
    cases.push([bytes, bytes].concat());
    for input in cases {
        let mut page = ptr::null_mut();
        // SAFETY: the buffers and output slot remain valid.
        assert_eq!(
            unsafe { fury_decode_page(schema.0, support::bytes(&input), 1, &mut page) },
            FURY_INVALID_FRAME
        );
        assert!(page.is_null());
    }
}

#[test]
fn bounded_mutation_smoke() {
    let schema = Schema::new(&[field(b"id", FURY_I64, false)]);
    let good = schema.encode(&[present(42)], 1);
    let bytes = good.as_slice();
    let cases = std::env::var("FURY_FUZZ_CASES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(2048);
    let mut rng = 17_u64;
    for i in 0..cases {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut input = bytes.to_vec();
        let index = (rng >> 32) as usize % input.len();
        input[index] ^= ((rng >> 24) as u8).max(1);
        if i % 5 == 0 {
            input.truncate(i % bytes.len());
        }
        let mut output = ptr::null_mut();
        // SAFETY: the input allocation always matches the supplied byte length.
        let status = unsafe { fury_decode_page(schema.0, support::bytes(&input), 1, &mut output) };
        if status == FURY_OK {
            assert!(!output.is_null());
            assert!(Page(output).view().0 <= 1);
        } else {
            assert_eq!(status, FURY_INVALID_FRAME);
            assert!(output.is_null());
        }
    }
}
