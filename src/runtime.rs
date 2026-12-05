//! Leaking bump allocator + panic handler — the Rust analogue of the Go
//! template's `runtime/gc_leaking_exported.go` (TinyGo's `-gc=custom`).
//!
//! Do NOT modify. Like the Go template's runtime package, this exists to
//! satisfy the host ABI, not to be customised per contract.
//!
//! Why a leaking allocator and not a real one: the host calls `alloc` INSIDE
//! the guest to make room for call arguments
//! (`runtime_ipc/wasm.go:goAllocString` -> `ExecuteRegistered("contract",
//! "alloc", ..)`), then keeps the returned pointer and writes through it.
//! Anything handed across the boundary must stay valid and unmoved for the
//! rest of the call. A contract invocation is short-lived and gas-metered, so
//! never freeing is both correct and cheaper than bookkeeping.

use core::alloc::{GlobalAlloc, Layout};

const PAGE_SIZE: usize = 64 * 1024;

/// Alignment of `max_align_t`, matching the TinyGo port's `heapAlign`.
const ALIGN: usize = 16;

extern "C" {
    /// Defined by wasm-ld: the first byte above the data segments.
    static __heap_base: u8;
}

static mut HEAP_PTR: usize = 0;
static mut HEAP_END: usize = 0;

#[inline]
fn align_up(n: usize) -> usize {
    (n + ALIGN - 1) & !(ALIGN - 1)
}

/// Bump-allocate `size` bytes. Never frees, never moves.
///
/// Fresh wasm linear memory is zero-initialised and we never hand the same
/// region out twice, so callers get zeroed memory without an explicit memset
/// (which would cost gas).
pub(crate) unsafe fn bump(size: usize) -> *mut u8 {
    if HEAP_PTR == 0 {
        HEAP_PTR = core::ptr::addr_of!(__heap_base) as usize;
        HEAP_END = core::arch::wasm32::memory_size::<0>() * PAGE_SIZE;
    }
    let n = align_up(if size == 0 { 1 } else { size });
    while HEAP_PTR + n > HEAP_END {
        let short = HEAP_PTR + n - HEAP_END;
        let pages = (short + PAGE_SIZE - 1) / PAGE_SIZE;
        // Double the heap like the TinyGo port, but never ask for less than
        // this allocation actually needs.
        let have = core::arch::wasm32::memory_size::<0>();
        let delta = if have > pages { have } else { pages };
        if core::arch::wasm32::memory_grow::<0>(delta) == usize::MAX {
            // Genuinely out of memory: trap, matching `-panic=trap`.
            core::arch::wasm32::unreachable()
        }
        HEAP_END = core::arch::wasm32::memory_size::<0>() * PAGE_SIZE;
    }
    let p = HEAP_PTR;
    HEAP_PTR += n;
    p as *mut u8
}

/// The allocator the HOST calls. Name and signature are load-bearing.
///
/// Exporting it is safe: `alloc` is on the node's entrypoint denylist
/// (`runtime_ipc/forbidden_entrypoint.go`), so an anonymous caller cannot
/// invoke it as an action to burn gas (pentest finding F30).
#[no_mangle]
pub unsafe extern "C" fn alloc(size: i32) -> i32 {
    bump(if size < 0 { 0 } else { size as usize }) as i32
}

/// The host calls `_initialize` before the entrypoint on the `go` runtime
/// (`runtime_ipc/wasm.go:611`). It tolerates the export being absent, but we
/// provide a no-op so there is one less difference from TinyGo contracts.
#[no_mangle]
pub extern "C" fn _initialize() {}

/// Rust's `alloc` crate (String, Vec, format!) runs on the same leaking bump
/// allocator, so anything handed to the host stays put for the whole call.
pub struct LeakingBump;

unsafe impl GlobalAlloc for LeakingBump {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // Our 16-byte alignment covers every layout a contract can reach;
        // trap rather than silently mis-align.
        if layout.align() > ALIGN {
            core::arch::wasm32::unreachable()
        }
        bump(layout.size())
    }
    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
        // Never free. See module docs.
    }
}
