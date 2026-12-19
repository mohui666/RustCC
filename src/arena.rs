//! Address-ordered free space for the RustLinux compiler. Only free spans
//! carry metadata, so small live token strings incur no header allocation.
use core::{
    alloc::{GlobalAlloc, Layout},
    ptr,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};
const BUSY: usize = usize::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
struct Span {
    len: u32,
    next: u32,
}
const UNIT: usize = size_of::<Span>();
pub struct Arena {
    bytes: AtomicPtr<u8>,
    capacity: AtomicUsize,
    head: AtomicUsize,
    failed: AtomicUsize,
}
impl Arena {
    pub const fn new() -> Self {
        Self {
            bytes: AtomicPtr::new(ptr::null_mut()),
            capacity: AtomicUsize::new(0),
            head: AtomicUsize::new(0),
            failed: AtomicUsize::new(0),
        }
    }
    /// # Safety
    /// Call once before use. The caller grants this allocator exclusive access
    /// to the aligned writable range for its entire lifetime.
    pub unsafe fn initialize(&self, start: *mut u8, len: usize) {
        assert!(!start.is_null() && start.addr().is_multiple_of(UNIT));
        assert!(len >= UNIT && len.is_multiple_of(UNIT) && len <= u32::MAX as usize);
        self.bytes.store(start, Ordering::Relaxed);
        self.put(0, len, len);
        self.capacity.store(len, Ordering::Release);
    }
    pub fn shortage(&self) -> Option<(usize, usize, usize)> {
        let failed = self.failed.load(Ordering::Relaxed);
        if failed == 0 {
            return None;
        }
        let capacity = self.capacity.load(Ordering::Acquire);
        let head = self.lock();
        let mut pos = head;
        let mut free = 0;
        let mut largest = 0;
        while pos < capacity {
            let (len, next) = self.get(pos);
            free += len;
            largest = largest.max(len);
            pos = next;
        }
        self.head.store(head, Ordering::Release);
        Some((failed, free, largest))
    }
    fn at(&self, pos: usize) -> *mut u8 {
        self.bytes.load(Ordering::Relaxed).wrapping_add(pos)
    }
    fn lock(&self) -> usize {
        loop {
            match self.head.swap(BUSY, Ordering::Acquire) {
                BUSY => core::hint::spin_loop(),
                pos => return pos,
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
        // UNIT bytes long. The capacity is both the list terminator and the length cap.
        unsafe {
            self.at(pos).cast::<Span>().write(Span {
                len: len as u32,
                next: next as u32,
            });
        }
    }
    fn link(&self, head: usize, prev: usize, next: usize) {
        let first = if prev == self.capacity.load(Ordering::Relaxed) {
            next
        } else {
            self.put(prev, self.get(prev).0, next);
            head
        };
        self.head.store(first, Ordering::Release);
    }

    // The IR and token vectors grow repeatedly. If the right neighbor is
    // free, extend the allocation without needing two copies at peak usage.
    fn grow(&self, end: usize, extra: usize) -> bool {
        let capacity = self.capacity.load(Ordering::Acquire);
        if end >= capacity || extra > capacity - end {
            return false;
        }
        let head = self.lock();
        let (mut prev, mut pos) = (capacity, head);
        while pos < end {
            prev = pos;
            pos = self.get(pos).1;
        }
        if pos == end {
            let (len, next) = self.get(pos);
            if len >= extra {
                let after = if len == extra {
                    next
                } else {
                    self.put(pos + extra, len - extra, next);
                    pos + extra
                };
                self.link(head, prev, after);
                return true;
            }
        }
        self.head.store(head, Ordering::Release);
        false
    }
    fn release(&self, pos: usize, mut len: usize) {
        let capacity = self.capacity.load(Ordering::Acquire);
        let head = self.lock();
        let (mut prev, mut next) = (capacity, head);
        while next < pos {
            prev = next;
            next = self.get(next).1;
        }
        if pos + len == next && next < capacity {
            let (right, after) = self.get(next);
            len += right;
            next = after;
        }
        if prev < capacity && prev + self.get(prev).0 == pos {
            self.put(prev, self.get(prev).0 + len, next);
            self.head.store(head, Ordering::Release);
        } else {
            self.put(pos, len, next);
            self.link(head, prev, pos);
        }
    }
}
// SAFETY: the allocator removes an aligned disjoint interval before returning
// it. dealloc reconstructs the exact size from the original layout.
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().next_multiple_of(UNIT);
        let capacity = self.capacity.load(Ordering::Acquire);
        if size > capacity {
            self.failed.store(size, Ordering::Relaxed);
            return ptr::null_mut();
        }
        let head = self.lock();
        let (mut prev, mut pos) = (capacity, head);
        while pos < capacity {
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
                    self.head.store(head, Ordering::Release);
                } else {
                    self.link(head, prev, after);
                }
                return self.at(start);
            }
            prev = pos;
            pos = next;
        }
        self.head.store(head, Ordering::Release);
        self.failed.store(size, Ordering::Relaxed);
        ptr::null_mut()
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        let pos = p.addr() - self.at(0).addr();
        self.release(pos, layout.size().next_multiple_of(UNIT));
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let old = layout.size().next_multiple_of(UNIT);
        let new = new_size.next_multiple_of(UNIT);
        let pos = p.addr() - self.at(0).addr();
        if new <= old {
            if new < old {
                self.release(pos + new, old - new);
            }
            return p;
        }
        if self.grow(pos + old, new - old) {
            return p;
        }
        let Ok(next) = Layout::from_size_align(new_size, layout.align()) else {
            return ptr::null_mut();
        };
        // SAFETY: the old allocation is still reserved. Only release it
        // after successfully copying to a new, disjoint aligned interval.
        unsafe {
            let q = self.alloc(next);
            if !q.is_null() {
                ptr::copy_nonoverlapping(p, q, layout.size());
                self.dealloc(p, layout);
            }
            q
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_in_place_and_move() {
        #[repr(align(64))]
        struct Block([u8; 1024]);
        let mut storage = Block([0; 1024]);
        let arena = Arena::new();
        let layout = |len| Layout::from_size_align(len, 64).unwrap();
        // SAFETY: storage outlives all allocations. Each reallocation uses
        // the current size and the same alignment. A failed resize retains
        // the original interval.
        unsafe {
            arena.initialize(storage.0.as_mut_ptr(), 1024);
            let p = arena.alloc(layout(211));
            assert!(!p.is_null());
            p.write_bytes(42, 211);
            assert_eq!(arena.realloc(p, layout(211), 927), p);
            assert_eq!(arena.realloc(p, layout(927), 211), p);
            let right = arena.alloc(layout(128));
            assert!(!right.is_null());
            assert!(arena.realloc(p, layout(211), 816).is_null());
            let q = arena.realloc(p, layout(211), 374);
            assert!(!q.is_null() && q != p && q.addr().is_multiple_of(64));
            assert!(std::slice::from_raw_parts(q, 211).iter().all(|&i| i == 42));
            arena.dealloc(q, layout(374));
            arena.dealloc(right, layout(128));
            let all = arena.alloc(layout(1024));
            assert!(!all.is_null());
            arena.dealloc(all, layout(1024));
        }
    }
    #[test]
    fn coalesce_after_alignment_gaps_and_oom() {
        #[repr(align(16))]
        struct Block([u8; 4096]);
        let mut storage = Block([0; 4096]);
        let arena = Arena::new();
        // SAFETY: storage is aligned, live and exclusively owned by arena until drop.
        unsafe { arena.initialize(storage.0.as_mut_ptr(), storage.0.len()) };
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
            assert_eq!(arena.shortage(), Some((all.size(), 0, 0)));
            arena.dealloc(p, all);
        }
    }
}
