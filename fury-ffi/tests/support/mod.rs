#![allow(dead_code)]

use fury_ffi::*;
use std::{ptr, slice};

pub fn bytes(value: &[u8]) -> FurySlice {
    FurySlice {
        data: value.as_ptr(),
        len: value.len(),
    }
}

pub fn present(bits: u64) -> FuryCell {
    FuryCell {
        bits: [bits, 0],
        state: FURY_PRESENT,
        ..Default::default()
    }
}

pub fn field(name: &[u8], kind: u32, nullable: bool) -> FuryField {
    FuryField {
        name: bytes(name),
        kind,
        nullable: u32::from(nullable),
    }
}

pub struct Schema(pub *mut FurySchema);

impl Schema {
    pub fn new(fields: &[FuryField]) -> Self {
        let mut output = ptr::null_mut();
        // SAFETY: each fixture field name lives through the call.
        let status =
            unsafe { fury_schema_new(bytes(b"Model"), fields.as_ptr(), fields.len(), &mut output) };
        assert_eq!(status, FURY_OK);
        assert!(!output.is_null());
        Self(output)
    }

    pub fn encode(&self, cells: &[FuryCell], rows: usize) -> Buffer {
        let mut output = FuryBuffer::default();
        // SAFETY: fixture references, schema and output live through the call.
        let status =
            unsafe { fury_encode_page(self.0, cells.as_ptr(), cells.len(), rows, &mut output) };
        assert_eq!(status, FURY_OK);
        Buffer(output)
    }

    pub fn decode(&self, input: &[u8], max: usize) -> Page {
        let mut output = ptr::null_mut();
        // SAFETY: input is borrowed throughout the call.
        let status = unsafe { fury_decode_page(self.0, bytes(input), max, &mut output) };
        assert_eq!(status, FURY_OK);
        assert!(!output.is_null());
        Page(output)
    }
}

impl Drop for Schema {
    fn drop(&mut self) {
        // SAFETY: this owner releases the handle once.
        unsafe { fury_schema_free(self.0) };
    }
}

pub struct Buffer(pub FuryBuffer);

impl Buffer {
    pub fn as_slice(&self) -> &[u8] {
        if self.0.len == 0 {
            return &[];
        }
        // SAFETY: this owner keeps the byte allocation alive.
        unsafe { slice::from_raw_parts(self.0.data, self.0.len) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: this owner releases the buffer once.
        unsafe { fury_buffer_free(std::mem::take(&mut self.0)) };
    }
}

pub struct Page(pub *mut FuryPage);

impl Page {
    pub fn view(&self) -> (usize, usize, &[FuryDecodedCell], &[u8]) {
        let mut output = FuryPageView::default();
        // SAFETY: no view can outlive this owner.
        assert_eq!(unsafe { fury_page_view(self.0, &mut output) }, FURY_OK);
        // SAFETY: page stores exactly rows * columns cells and input.len bytes.
        let cells = unsafe { slice::from_raw_parts(output.cells, output.rows * output.columns) };
        let bytes = unsafe { slice::from_raw_parts(output.input.data, output.input.len) };
        (output.rows, output.columns, cells, bytes)
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: this owner releases the page once and has no live views.
        unsafe { fury_page_free(self.0) };
    }
}
