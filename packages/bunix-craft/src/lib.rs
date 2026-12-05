//! C ABI over craft-libs. One entry point dispatches named ops. Every output buffer is owned
//! by the library until the caller returns it to `bunix_craft_free`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use serde_json::{Value, json};

const OK: i32 = 0;
const INVALID_ARGUMENT: i32 = 1;
const UNSUPPORTED_OP: i32 = 2;
const REJECTED: i32 = 3;
const PANICKED: i32 = 4;

/// shortcut: fixed cap on entries listed per archive, raise it or make it an op option when a caller needs more.
const MAX_ZIP_ENTRIES: u64 = 65_536;

/// A failed op: its status code and a message.
type Failure = (i32, String);

#[unsafe(no_mangle)]
pub extern "C" fn bunix_craft_abi_version() -> u32 {
    1
}

/// Runs `op` on `data`. On return `*out_ptr`/`*out_len` always hold a buffer that the caller
/// frees with `bunix_craft_free`. Status 0 means the buffer is the result: JSON for `sniff` and
/// `zip.list`, PNG bytes for `png.encode`. Any other status means it is a UTF-8 message.
///
/// `png.encode` takes `data` as width and height (u32 little-endian each) followed by RGBA8 samples.
///
/// # Safety
/// `op` and `data` must be readable for their lengths; a null pointer is allowed with length 0.
/// `out_ptr` and `out_len` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_craft_call(
    op: *const u8,
    op_len: usize,
    data: *const u8,
    data_len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if out_ptr.is_null() || out_len.is_null() {
        return INVALID_ARGUMENT;
    }
    let (status, output) = match unsafe { call(op, op_len, data, data_len) } {
        Ok(bytes) => (OK, bytes),
        Err((status, message)) => (status, message.into_bytes()),
    };
    let boxed = output.into_boxed_slice();
    let len = boxed.len();
    unsafe {
        *out_len = len;
        *out_ptr = Box::into_raw(boxed).cast::<u8>();
    }
    status
}

/// Frees a buffer returned by `bunix_craft_call`. `ptr` and `len` must be the pair it returned.
///
/// # Safety
/// `ptr`/`len` must come from one `bunix_craft_call` output and must not be freed twice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_craft_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// Borrows `len` bytes at `ptr`. A null pointer is valid only with length 0.
///
/// # Safety
/// The caller guarantees `ptr` is readable for `len` bytes for the lifetime `'a`.
unsafe fn input<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() || len > isize::MAX as usize {
        return None;
    }
    Some(unsafe { slice::from_raw_parts(ptr, len) })
}

/// # Safety
/// Same contract as `bunix_craft_call` for `op` and `data`.
unsafe fn call(
    op: *const u8,
    op_len: usize,
    data: *const u8,
    data_len: usize,
) -> Result<Vec<u8>, Failure> {
    let op = unsafe { input(op, op_len) }
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .ok_or((INVALID_ARGUMENT, "op is not readable UTF-8".to_owned()))?;
    let data = unsafe { input(data, data_len) }.ok_or((
        INVALID_ARGUMENT,
        "data pointer is null or too long".to_owned(),
    ))?;
    catch_unwind(AssertUnwindSafe(|| dispatch(op, data)))
        .unwrap_or_else(|_| Err((PANICKED, "craft-libs panicked".to_owned())))
}

fn dispatch(op: &str, data: &[u8]) -> Result<Vec<u8>, Failure> {
    match op {
        "sniff" => {
            let kind = craft_sniff::identify(data)
                .map(|kind| json!({ "mime": kind.mime_type(), "extension": kind.extension() }))
                .unwrap_or(Value::Null);
            serde_json::to_vec(&kind).map_err(rejected)
        }
        "zip.list" => zip_list(data),
        "png.encode" => png_encode(data),
        _ => Err((UNSUPPORTED_OP, format!("unknown op {op}"))),
    }
}

fn zip_list(data: &[u8]) -> Result<Vec<u8>, Failure> {
    // Listing reads no entry data, so the byte budget is never charged.
    let limits = craft_zip::Limits {
        max_entries: MAX_ZIP_ENTRIES,
        max_total_bytes: 0,
    };
    let mut archive = craft_zip::Archive::open(data, limits).map_err(rejected)?;
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let name = archive.entry_name(index).map_err(rejected)?;
        let is_dir = archive.entry_is_dir(index).map_err(rejected)?;
        let sizes = archive.entry_sizes(index).map_err(rejected)?;
        // Names with path-traversal components yield None and are skipped, as `Archive::names` does.
        let (Some(name), Some(is_dir), Some((size, compressed_size))) = (name, is_dir, sizes)
        else {
            continue;
        };
        entries.push(json!({ "name": name, "isDir": is_dir, "size": size, "compressedSize": compressed_size }));
    }
    serde_json::to_vec(&entries).map_err(rejected)
}

fn png_encode(data: &[u8]) -> Result<Vec<u8>, Failure> {
    let (dims, samples) = data.split_first_chunk::<8>().ok_or((
        INVALID_ARGUMENT,
        "png.encode input must start with width and height".to_owned(),
    ))?;
    let [w0, w1, w2, w3, h0, h1, h2, h3] = *dims;
    let width = u32::from_le_bytes([w0, w1, w2, w3]);
    let height = u32::from_le_bytes([h0, h1, h2, h3]);
    let mut out = Vec::new();
    craft_png::write_8bit(&mut out, width, height, craft_png::Layout::Rgba, samples)
        .map_err(rejected)?;
    Ok(out)
}

fn rejected(error: impl std::fmt::Display) -> Failure {
    (REJECTED, error.to_string())
}
