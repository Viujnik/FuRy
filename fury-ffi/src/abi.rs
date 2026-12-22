use std::{
    mem::size_of,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
};

pub type FuryStatus = u32;
pub const FURY_OK: FuryStatus = 0;
pub const FURY_INVALID_ARGUMENT: FuryStatus = 1;
pub const FURY_INVALID_SCHEMA: FuryStatus = 2;
pub const FURY_INVALID_FRAME: FuryStatus = 3;
pub const FURY_INTERNAL_ERROR: FuryStatus = 5;

pub type AbiResult<T> = Result<T, FuryStatus>;

#[unsafe(no_mangle)]
pub extern "C" fn fury_abi_version() -> u32 {
    1
}

/// Borrows caller-provided bytes for the duration of the call.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FurySlice {
    pub data: *const u8,
    pub len: usize,
}

impl FurySlice {
    /// # Safety
    /// The caller must keep this slice readable and immutable for the returned lifetime.
    pub unsafe fn borrow<'a>(self, max: usize) -> AbiResult<&'a [u8]> {
        // SAFETY: the caller supplies a readable, immutable allocation.
        unsafe { borrow(self.data, self.len, max) }
    }
}

/// An owned byte buffer returned by the library and released by fury_buffer_free.
#[repr(C)]
#[derive(Default)]
pub struct FuryBuffer {
    pub data: *mut u8,
    pub len: usize,
}

impl FuryBuffer {
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            return Self::default();
        }
        let len = bytes.len();
        let data = Box::into_raw(bytes.into_boxed_slice()).cast::<u8>();
        Self { data, len }
    }
}

/// Release an owned byte buffer.
///
/// # Safety
/// Pass an unmodified result from this library exactly once, or an empty buffer.
/// No thread may access the bytes after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fury_buffer_free(buffer: FuryBuffer) {
    if !buffer.data.is_null() {
        let slice = ptr::slice_from_raw_parts_mut(buffer.data, buffer.len);
        // SAFETY: this is the exact boxed slice returned by from_vec.
        unsafe { drop(Box::from_raw(slice)) };
    }
}

/// # Safety
/// The caller must provide initialized, immutable elements for the returned lifetime.
pub unsafe fn borrow<'a, T>(data: *const T, len: usize, max: usize) -> AbiResult<&'a [T]> {
    if len > max || len > (isize::MAX as usize) / size_of::<T>().max(1) {
        return Err(FURY_INVALID_ARGUMENT);
    }
    if len == 0 {
        return Ok(&[]);
    }
    if data.is_null() || !data.is_aligned() {
        return Err(FURY_INVALID_ARGUMENT);
    }
    // SAFETY: the caller guarantees enough initialized, immutable elements.
    Ok(unsafe { std::slice::from_raw_parts(data, len) })
}

/// # Safety
/// Any non-null, aligned output must be writable and own no live allocation.
pub unsafe fn init_output<T: Default>(output: *mut T) -> AbiResult<()> {
    if output.is_null() || !output.is_aligned() {
        return Err(FURY_INVALID_ARGUMENT);
    }
    // SAFETY: the caller guarantees exclusive, writable output storage.
    unsafe { output.write(T::default()) };
    Ok(())
}

pub fn boundary(operation: impl FnOnce() -> AbiResult<()>) -> FuryStatus {
    match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(())) => FURY_OK,
        Ok(Err(status)) => status,
        Err(_) => FURY_INTERNAL_ERROR,
    }
}
