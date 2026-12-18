//! Directory entries and open descriptions have distinct lifetimes.
//! Seeking beyond EOF creates holes without allocating their contents.
use super::*;
use alloc::{boxed::Box, rc::Rc};
use core::cell::RefCell;

const PAGE: usize = 4096;
#[derive(Default)]
pub(super) struct Data {
    len: usize,
    blocks: BTreeMap<usize, Box<[u8; PAGE]>>,
}
pub(super) type Entry = Rc<RefCell<Data>>;
pub(super) struct File {
    data: Entry,
    pos: usize,
    flags: i64,
}
impl File {
    pub(super) fn open(data: &Entry, flags: i64) -> Self {
        if flags & 512 != 0 {
            *data.borrow_mut() = Data::default();
        }
        let pos = if flags & 1024 != 0 {
            data.borrow().len
        } else {
            0
        };
        Self {
            data: data.clone(),
            pos,
            flags,
        }
    }
    pub(super) fn seek(&mut self, by: i64, how: i64) -> i64 {
        let base = match how {
            0 => 0,
            1 => self.pos,
            2 => self.data.borrow().len,
            _ => return -1,
        };
        let Some(next) = (base as i64)
            .checked_add(by)
            .and_then(|n| usize::try_from(n).ok())
        else {
            return -1;
        };
        self.pos = next;
        next as i64
    }
    pub(super) fn read(&mut self, dst: &mut [u8]) -> i64 {
        if self.flags & 3 == 1 {
            return -1;
        }
        let data = self.data.borrow();
        let n = dst.len().min(data.len.saturating_sub(self.pos));
        let mut i = 0;
        while i < n {
            let at = self.pos % PAGE;
            let count = (PAGE - at).min(n - i);
            let out = &mut dst[i..i + count];
            if let Some(block) = data.blocks.get(&(self.pos / PAGE)) {
                out.copy_from_slice(&block[at..at + count]);
            } else {
                out.fill(0);
            }
            self.pos += count;
            i += count;
        }
        n as i64
    }
    pub(super) fn write(&mut self, src: &[u8]) -> i64 {
        if self.flags & 3 == 0 {
            return -1;
        }
        let mut data = self.data.borrow_mut();
        if self.flags & 1024 != 0 {
            self.pos = data.len;
        }
        if self
            .pos
            .checked_add(src.len())
            .is_none_or(|n| n > isize::MAX as usize)
        {
            return -1;
        }
        let mut i = 0;
        while i < src.len() {
            let at = self.pos % PAGE;
            let count = (PAGE - at).min(src.len() - i);
            let block = data
                .blocks
                .entry(self.pos / PAGE)
                .or_insert_with(|| Box::new([0; PAGE]));
            block[at..at + count].copy_from_slice(&src[i..i + count]);
            self.pos += count;
            i += count;
        }
        if !src.is_empty() {
            data.len = data.len.max(self.pos);
        }
        src.len() as i64
    }
}
