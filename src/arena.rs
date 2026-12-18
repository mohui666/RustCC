//! Address-ordered free space for the RustLinux compiler. Only free spans
//! carry metadata, so small live token strings incur no header allocation.
use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
// Keep the static arena zero-initialized so it occupies only ELF .bss.
// A valid encoded head is its byte offset plus one.
const FRESH: usize = 0;
const BUSY: usize = usize::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
struct Span {
    len: u32,
    next: u32,
}
const UNIT: usize = size_of::<Span>();
#[repr(C, align(16))]
pub struct Arena<const N: usize> {
    bytes: UnsafeCell<[u8; N]>,
    head: AtomicUsize,
}
// SAFETY: only the holder of the head lock touches free spans. Disjoint
// allocated regions belong exclusively to the caller until deallocation.
unsafe impl<const N: usize> Sync for Arena<N> {}

impl<const N: usize> Arena<N> {
    pub const fn new() -> Self {
        assert!(N >= UNIT && N.is_multiple_of(UNIT) && N <= u32::MAX as usize);
        Self {
            bytes: UnsafeCell::new([0; N]),
            head: AtomicUsize::new(FRESH),
        }
    }
    fn at(&self, pos: usize) -> *mut u8 {
        self.bytes.get().cast::<u8>().wrapping_add(pos)
    }
    fn lock(&self) -> usize {
        loop {
            match self.head.swap(BUSY, Ordering::Acquire) {
                BUSY => core::hint::spin_loop(),
                FRESH => {
                    self.put(0, N, N);
                    return 0;
                }
                pos => return pos - 1,
            }
        }
    }
    fn get(&self, pos: usize) -> (usize, usize) {
        // SAFETY: pos is from the locked free list, is UNIT-aligned, and
        // names a previously initialized free span of at least UNIT bytes.
        let s = unsafe { self.at(pos).cast::<Span>().read() };
        (s.len as usize, s.next as usize)
    }
    fn put(&self, pos: usize, len: usize, next: usize) {
        // SAFETY: every inserted range is free, UNIT-aligned and at least
        // UNIT bytes long. N is both the list terminator and the length cap.
        unsafe {
            self.at(pos).cast::<Span>().write(Span {
                len: len as u32,
                next: next as u32,
            });
        }
    }
    fn link(&self, head: usize, prev: usize, next: usize) {
        let first = if prev == N {
            next
        } else {
            self.put(prev, self.get(prev).0, next);
            head
        };
        self.head.store(first + 1, Ordering::Release);
    }
}
// SAFETY: the allocator removes an aligned disjoint interval before returning
// it. dealloc reconstructs the exact size from the original layout.
unsafe impl<const N: usize> GlobalAlloc for Arena<N> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().next_multiple_of(UNIT);
        if size > N {
            return ptr::null_mut();
        }
        let head = self.lock();
        let (mut prev, mut pos) = (N, head);
        while pos < N {
            let (len, next) = self.get(pos);
            let pad = self.at(pos).align_offset(layout.align());
            if pad <= len && size <= len - pad {
                let start = pos + pad;
                let end = start + size;
                let after = if end < pos + len {
                    self.put(end, pos + len - end, next);
                    end
                } else {
                    next
                };
                if pad != 0 {
                    self.put(pos, pad, after);
                    self.head.store(head + 1, Ordering::Release);
                } else {
                    self.link(head, prev, after);
                }
                return self.at(start);
            }
            prev = pos;
            pos = next;
        }
        self.head.store(head + 1, Ordering::Release);
        ptr::null_mut()
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        let pos = p.addr() - self.at(0).addr();
        let mut len = layout.size().next_multiple_of(UNIT);
        let head = self.lock();
        let (mut prev, mut next) = (N, head);
        while next < pos {
            prev = next;
            next = self.get(next).1;
        }
        if pos + len == next && next < N {
            let (right, after) = self.get(next);
            len += right;
            next = after;
        }
        if prev < N && prev + self.get(prev).0 == pos {
            self.put(prev, self.get(prev).0 + len, next);
            self.head.store(head + 1, Ordering::Release);
        } else {
            self.put(pos, len, next);
            self.link(head, prev, pos);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesce_after_alignment_gaps_and_oom() {
        let arena = Arena::<4096>::new();
        let mut live = Vec::new();
        for i in 0..1000usize {
            let layout = Layout::from_size_align(1 + i * 71 % 191, 1 << (i % 8)).unwrap();
            // SAFETY: each successful allocation is checked, filled within
            // bounds, and freed exactly once with its original layout.
            let p = unsafe { arena.alloc(layout) };
            if !p.is_null() {
                assert!(p.addr().is_multiple_of(layout.align()));
                // SAFETY: p owns layout.size() writable bytes.
                unsafe { p.write_bytes(i as u8, layout.size()) };
                live.push((p, layout, i as u8));
            }
            if (i % 3 != 0 || p.is_null()) && !live.is_empty() {
                let (p, layout, v) = live.swap_remove(i * 31 % live.len());
                // SAFETY: the selected span remains live until deallocation.
                unsafe {
                    assert!(
                        std::slice::from_raw_parts(p, layout.size())
                            .iter()
                            .all(|&b| b == v)
                    );
                    arena.dealloc(p, layout);
                }
            }
        }
        for (p, layout, _) in live {
            // SAFETY: all remaining pairs are disjoint, live allocations.
            unsafe {
                arena.dealloc(p, layout);
            }
        }
        let all = Layout::from_size_align(4096, 8).unwrap();
        // SAFETY: a single valid request consumes the entire coalesced region.
        unsafe {
            let p = arena.alloc(all);
            assert!(!p.is_null());
            assert!(arena.alloc(all).is_null());
            arena.dealloc(p, all);
        }
    }
}
