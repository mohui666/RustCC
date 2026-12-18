//! Guest addresses remain offsets. A mapped allocation owns its own backing
//! store, independent of stack growth and other, possibly sparse, mappings.
use super::*;
use core::ops::{Index, IndexMut, Range, RangeFrom};

// Leave the sign bit clear so guest pointers round-trip through intptr_t.
pub(super) const MAP_BASE: usize = 1usize << (usize::BITS - 2);
pub(super) struct Memory {
    low: Vec<u8>,
    maps: BTreeMap<usize, Vec<u8>>,
}

impl Memory {
    pub(super) fn image(m: &Module, heap: bool) -> Result<Vec<u8>> {
        // A zeroed allocation lets the host lazily provide .bss pages.
        // Keep room for argv, environment, stack and the initial arena
        // without copying the entire image when entering main.
        let size = m.memory_size();
        let extra = 65536 + usize::from(heap) * 524288;
        let capacity = size
            .checked_add(extra)
            .filter(|&n| n < MAP_BASE)
            .ok_or_else(|| error(0, "cannot reserve interpreter image"))?;
        let mut mem = vec![0u8; capacity];
        mem.truncate(size);
        mem[..m.data.len()].copy_from_slice(&m.data);
        Ok(mem)
    }
    pub(super) fn new(low: Vec<u8>) -> Self {
        Self {
            low,
            maps: BTreeMap::new(),
        }
    }
    pub(super) fn map(&mut self, bytes: usize) -> i64 {
        let Some(n) = bytes.checked_next_multiple_of(4096).filter(|&n| n != 0) else {
            return 0;
        };
        let mut start = MAP_BASE;
        for (&addr, data) in &self.maps {
            if addr - start >= n {
                break;
            }
            start = addr + data.len();
        }
        if n > isize::MAX as usize - start {
            return 0;
        }
        let mut region = Vec::new();
        if region.try_reserve_exact(n).is_err() {
            return 0;
        }
        region.resize(n, 0);
        self.maps.insert(start, region);
        start as i64
    }
    pub(super) fn unmap(&mut self, addr: usize, len: usize) -> Result<i64> {
        if self
            .maps
            .get(&addr)
            .is_none_or(|region| Some(region.len()) != len.checked_next_multiple_of(4096))
        {
            return Err(fault());
        }
        self.maps.remove(&addr);
        Ok(0)
    }
    fn base(&self, addr: usize) -> Option<usize> {
        if addr < MAP_BASE {
            Some(0)
        } else {
            self.maps.range(..=addr).next_back().map(|(&p, _)| p)
        }
    }
    fn block(&self, base: usize) -> &[u8] {
        if base == 0 {
            &self.low
        } else {
            &self.maps[&base]
        }
    }
    fn block_mut(&mut self, base: usize) -> &mut [u8] {
        if base == 0 {
            &mut self.low
        } else {
            self.maps.get_mut(&base).unwrap()
        }
    }
    pub(super) fn get(&self, r: RangeFrom<usize>) -> Option<&[u8]> {
        let base = self.base(r.start)?;
        self.block(base).get(r.start - base..)
    }
    pub(super) fn contains(&self, p: usize, n: usize) -> bool {
        self.get(p..).is_some_and(|s| n <= s.len())
    }
    pub(super) fn grow(&mut self, start: usize, end: usize) -> Result<()> {
        if end < start {
            return Err(fault());
        }
        if start < MAP_BASE && end > self.low.len() {
            if end >= MAP_BASE || self.low.try_reserve(end - self.low.len()).is_err() {
                return Err(error(0, "interpreter stack exhausted"));
            }
            self.low[start..].fill(0);
            self.low.resize(end, 0);
        } else {
            if !self.contains(start, end - start) {
                return Err(fault());
            }
            self[start..end].fill(0);
        }
        Ok(())
    }
    pub(super) fn copy_within(&mut self, src: Range<usize>, dst: usize) {
        let a = self.base(src.start).unwrap();
        let b = self.base(dst).unwrap();
        if a == b {
            self.block_mut(a)
                .copy_within(src.start - a..src.end - a, dst - b);
        } else if b == 0 {
            self.low[dst..dst + src.len()]
                .copy_from_slice(&self.maps[&a][src.start - a..src.end - a]);
        } else if a == 0 {
            self.maps.get_mut(&b).unwrap()[dst - b..dst - b + src.len()]
                .copy_from_slice(&self.low[src]);
        } else {
            let mut block = self.maps.remove(&b).unwrap();
            block[dst - b..dst - b + src.len()]
                .copy_from_slice(&self.maps[&a][src.start - a..src.end - a]);
            self.maps.insert(b, block);
        }
    }
}
impl Index<Range<usize>> for Memory {
    type Output = [u8];
    fn index(&self, r: Range<usize>) -> &Self::Output {
        let base = self.base(r.start).unwrap();
        &self.block(base)[r.start - base..r.end - base]
    }
}
impl IndexMut<Range<usize>> for Memory {
    fn index_mut(&mut self, r: Range<usize>) -> &mut Self::Output {
        let base = self.base(r.start).unwrap();
        &mut self.block_mut(base)[r.start - base..r.end - base]
    }
}
impl Index<RangeFrom<usize>> for Memory {
    type Output = [u8];
    fn index(&self, r: RangeFrom<usize>) -> &Self::Output {
        self.get(r).unwrap()
    }
}
