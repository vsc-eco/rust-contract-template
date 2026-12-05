//! String marshalling across the host/guest boundary.
//!
//! Strings cross as a pointer to an 8-byte little-endian header
//! `{ data_ptr: u32, len: u32 }` with a UTF-8 payload — i.e. a **Go string
//! header** (`runtime_ipc/wasm.go:goAllocString` / `goReadString`). This is
//! NOT AssemblyScript's layout (UTF-16 + object header, `__new` with rtId 2),
//! which is why a contract declaring `runtime: "assembly-script"` cannot
//! share this code.
//!
//! Every `sdk.*` host function takes N i32 string pointers and returns ONE
//! i32 string pointer: `modules/wasm/sdk/types/sdk_types.go:98` maps every Go
//! type to `ValType_I32` unconditionally, and the host wrappers all return a
//! single `SdkResult`.

use crate::runtime::bump;
use alloc::string::String;

/// Go string header as it appears in linear memory.
#[repr(C)]
#[derive(Copy, Clone)]
struct GoStr {
    ptr: u32,
    len: u32,
}

/// Borrow a host-provided string without copying.
///
/// Returns `None` only for a null header pointer. An empty string and a
/// host-side "missing" both arrive as `Some("")` in practice — the node
/// returns `""` for an absent db key — so do not use this to distinguish
/// them. The Go SDK has the same limitation (`*string` that is non-nil and
/// empty).
pub unsafe fn str_in_opt(p: i32) -> Option<&'static str> {
    if p == 0 {
        return None;
    }
    let h = *(p as *const GoStr);
    if h.ptr == 0 || h.len == 0 {
        return Some("");
    }
    let bytes = core::slice::from_raw_parts(h.ptr as *const u8, h.len as usize);
    // The node rejects a non-UTF-8 payload before execution, so the fallback
    // is belt-and-braces rather than a real path.
    Some(core::str::from_utf8(bytes).unwrap_or(""))
}

/// Borrow a host-provided string, treating null as empty.
pub unsafe fn str_in(p: i32) -> &'static str {
    str_in_opt(p).unwrap_or("")
}

/// Owned copy of a host-provided string.
pub unsafe fn string_in(p: i32) -> String {
    String::from(str_in(p))
}

/// Hand a string to the host: allocate the payload, then a header pointing at
/// it, and return the header pointer. Mirrors `goAllocString`.
pub unsafe fn str_out(s: &str) -> i32 {
    let b = s.as_bytes();
    let data = bump(b.len());
    core::ptr::copy_nonoverlapping(b.as_ptr(), data, b.len());
    let hdr = bump(8) as *mut GoStr;
    *hdr = GoStr {
        ptr: data as u32,
        len: b.len() as u32,
    };
    hdr as i32
}
