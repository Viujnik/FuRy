use crate::abi::{FURY_INVALID_ARGUMENT, FuryBuffer, FuryStatus, borrow, boundary, init_output};
use crate::schema::{FurySchema, schema_ref};
use crate::value::{FuryCell, input_value, projected_input};
use fury_core::{
    encoder::{
        DecodeLimits,
        row::{append_projected_row, append_row},
    },
    error::FuryError,
};

/// Encode complete rows in descriptor order. One row is one v3 frame.
///
/// # Safety
/// `schema` must be a live handle. `cells` must describe `cell_count` entries
/// with readable storage for each nonempty string or bytes value.
/// `output` must be writable, disjoint from input, and hold no live allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_encode_page(
    schema: *const FurySchema,
    cells: *const FuryCell,
    cell_count: usize,
    rows: usize,
    output: *mut FuryBuffer,
) -> FuryStatus {
    boundary(|| {
        // SAFETY: all input and output storage remains valid for this call.
        unsafe { init_output(output)? };
        let schema = unsafe { schema_ref(schema)? };
        let limits = DecodeLimits::default();
        let columns = schema.model.fields_count();
        if rows > limits.max_collection_items || rows.checked_mul(columns) != Some(cell_count) {
            return Err(FURY_INVALID_ARGUMENT);
        }
        let cells = unsafe { borrow(cells, cell_count, limits.max_total_values)? };
        let mut page = Vec::new();
        let mut bytes_left = limits.max_frame_bytes;
        for row in cells.chunks_exact(columns) {
            let mut row = row.iter();
            let invalid_cell = |_| FuryError::Encoding("invalid native cell".into());
            let result = if schema.has_blobs {
                append_projected_row(&mut page, &schema.model, &limits, |field| {
                    let cell = row.next().expect("row shape was checked");
                    // SAFETY: the cell's variable-length data is part of the input.
                    unsafe { projected_input(cell, field.field_type(), &mut bytes_left) }
                        .map_err(invalid_cell)
                })
            } else {
                append_row(&mut page, &schema.model, &limits, |field| {
                    let cell = row.next().expect("row shape was checked");
                    // SAFETY: the scalar cell is part of the input.
                    unsafe { input_value(cell, field.field_type(), &mut bytes_left) }
                        .map_err(invalid_cell)
                })
            };
            result.map_err(|_| FURY_INVALID_ARGUMENT)?;
        }
        let result = FuryBuffer::from_vec(page);
        // SAFETY: the caller owns the output slot.
        unsafe { output.write(result) };
        Ok(())
    })
}
