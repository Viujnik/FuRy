use crate::abi::{
    AbiResult, FURY_INVALID_ARGUMENT, FURY_INVALID_FRAME, FurySlice, FuryStatus, boundary,
    init_output,
};
use crate::schema::{FurySchema, schema_ref};
use crate::value::{FuryDecodedCell, output_value};
use fury_core::{
    encoder::{
        DecodeLimits,
        page::{PageReader, ScalarField},
    },
    schema::registry::ModelSchema,
};
use std::borrow::Cow;

/// Rust-owned source bytes and scalar cells. View pointers remain stable until free.
pub struct FuryPage {
    input: Vec<u8>,
    cells: Vec<FuryDecodedCell>,
    rows: usize,
    columns: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct FuryPageView {
    pub input: FurySlice,
    pub cells: *const FuryDecodedCell,
    pub rows: usize,
    pub columns: usize,
}

/// Decode a bounded page into row-major cells. A result owns the bytes it needs.
///
/// # Safety
/// `schema` must be live, the input must remain readable for this call, and
/// `output` must be writable, disjoint from the input and hold no live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_decode_page(
    schema: *const FurySchema,
    input: FurySlice,
    max_rows: usize,
    output: *mut *mut FuryPage,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: the caller owns the output slot and all borrowed storage.
        unsafe { init_output(output)? };
        let schema = &unsafe { schema_ref(schema)? }.model;
        let bytes = unsafe { input.borrow(DecodeLimits::default().max_frame_bytes)? };
        let page = decode_page(schema, Cow::Borrowed(bytes), max_rows)?;
        // SAFETY: the caller owns this output slot and will release the handle.
        unsafe { output.write(Box::into_raw(page)) };
        Ok(())
    })
}

/// Validate a page and build its native scalar view. Rust-owned input is reused.
pub fn decode_page(
    schema: &ModelSchema,
    input: Cow<'_, [u8]>,
    max_rows: usize,
) -> AbiResult<Box<FuryPage>> {
    let limits = DecodeLimits::default();
    if max_rows > limits.max_collection_items || input.len() > limits.max_frame_bytes {
        return Err(FURY_INVALID_ARGUMENT);
    }
    let bytes = input.as_ref();
    let mut reader =
        PageReader::new(bytes, schema, max_rows, &limits).map_err(|_| FURY_INVALID_FRAME)?;
    let columns = schema.fields_count();
    let mut cells = Vec::new();
    let mut rows = 0;
    while let Some(mut frame) = reader.next_frame().map_err(|_| FURY_INVALID_FRAME)? {
        let offset = cells.len();
        cells.resize(offset + columns, FuryDecodedCell::default());
        while let Some(field) = frame.next_scalar(schema).map_err(|_| FURY_INVALID_FRAME)? {
            if let ScalarField::Known { index, value } = field {
                cells[offset + index] = output_value(value, bytes)?;
            }
        }
        rows += 1;
    }
    Ok(Box::new(FuryPage {
        input: input.into_owned(),
        cells,
        rows,
        columns,
    }))
}

/// Borrow the decoded cells and backing bytes until the page is freed.
///
/// # Safety
/// `page` must be live. The caller may read the result but must neither mutate
/// its buffers nor read them concurrently with or after fury_page_free.
/// `output` must be writable and disjoint from all page storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_page_view(
    page: *const FuryPage,
    output: *mut FuryPageView,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: the caller owns the output slot.
        unsafe { init_output(output)? };
        if !page.is_aligned() {
            return Err(FURY_INVALID_ARGUMENT);
        }
        // SAFETY: the caller keeps the handle alive.
        let page = unsafe { page.as_ref() }.ok_or(FURY_INVALID_ARGUMENT)?;
        let view = FuryPageView {
            input: FurySlice {
                data: page.input.as_ptr(),
                len: page.input.len(),
            },
            cells: page.cells.as_ptr(),
            rows: page.rows,
            columns: page.columns,
        };
        // SAFETY: the caller owns the output slot.
        unsafe { output.write(view) };
        Ok(())
    })
}

/// Release an owned decoded page.
///
/// # Safety
/// Pass a live handle exactly once or pass a null pointer.
/// All page views must be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_page_free(page: *mut FuryPage) {
    if !page.is_null() {
        // SAFETY: the caller owns this page and is releasing it once.
        unsafe { drop(Box::from_raw(page)) };
    }
}
