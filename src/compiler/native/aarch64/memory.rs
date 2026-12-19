use super::super::super::ir::Op;
use super::*;

impl Arm<'_> {
    pub(super) fn mem(&mut self, load: bool, k: K, r: u32, base: u32, off: i64) {
        if base == 29
            && off < 0
            && let Some(slot) = self.locals.slot((-off) as usize)
        {
            if let Some(t) = self.locals.kind(slot)
                && (!load || k == t)
            {
                if load {
                    self.mov(r, slot);
                    return;
                }
                self.extend(slot, r, t);
                return;
            }
            if load {
                match k {
                    K::L | K::UL | K::D => self.mov(r, slot),
                    K::U | K::F => self.emit(0x2a0003e0 | slot << 16 | r),
                    K::I => self.emit(0x93407c00 | slot << 5 | r),
                    _ => {
                        self.mov(r, slot);
                        self.normalize(k, r);
                    }
                }
            } else {
                self.mov(slot, r);
            }
            return;
        }
        let off = if base == 29 && off < 0 {
            self.e.stack_offset((-off) as usize)
        } else {
            off
        };
        let (base, off) = if base == 29 {
            self.locals.frame(off).unwrap_or((base, off))
        } else {
            (base, off)
        };
        let size = k.size() as i64;
        let op = if load {
            match k {
                K::I8 => 0x39800000,
                K::U8 => 0x39400000,
                K::I16 => 0x79800000,
                K::U16 => 0x79400000,
                K::I => 0xb9800000,
                K::U | K::F => 0xb9400000,
                _ => 0xf9400000,
            }
        } else {
            0x39000000 | size.trailing_zeros() << 30
        };
        if off >= 0 && off % size == 0 && off / size < 4096 {
            self.emit(op | ((off / size) as u32) << 10 | base << 5 | r);
        } else if (-256..256).contains(&off) {
            self.emit((op & !0x01000000) | ((off as u32 & 511) << 12) | base << 5 | r);
        } else {
            self.add(17, base, off);
            self.emit(op | 17 << 5 | r);
        }
    }
    // Use v16..v23 without disturbing the integer expression registers.
    // The last chunk ends exactly at the end of the object. For a copy,
    // load all source bytes before writing even if the objects alias.
    pub(super) fn fixed_size(&mut self, n: usize, fill: bool) -> bool {
        if n == 0 {
            return true;
        }
        if n > 128 {
            return false;
        }
        let width = (1usize << n.ilog2()).min(16);
        let count = n.div_ceil(width);
        let op = match width {
            16 => 0x3c800000,
            8 => 0xfc000000,
            4 => 0xbc000000,
            2 => 0x7c000000,
            _ => 0x3c000000,
        };
        let chunk = |i: usize| {
            let off = (i * width).min(n - width);
            op | (off as u32) << 12 | 16 | if fill { 0 } else { i as u32 }
        };
        if fill {
            self.emit(0x4f00e410); // movi v16.16b,#0
        } else {
            for i in 0..count {
                self.emit(chunk(i) | 0x00400020);
            }
        }
        for i in 0..count {
            self.emit(chunk(i));
        }
        true
    }
    // x0 = original destination. Load both 128-bit vectors before either
    // store, including when the input and output overlap by a single byte.
    pub(super) fn move_bytes(&mut self, fill: bool) {
        self.transfer(fill, false);
    }
    pub(super) fn transfer(&mut self, fill: bool, bulk: bool) {
        if fill {
            self.mov(3, 0);
            self.emit(0x4e010c20); // dup v0.16b,w1
            self.block(Bytes::Fill, false, bulk);
        } else {
            self.code(&[0xcb010003, 0xeb02007f]);
            let forward = self.hole(0x54000002);
            self.code(&[0x8b020003, 0x8b020021]);
            self.block(Bytes::Move, true, bulk);
            let done = self.hole(0x14000000);
            self.here(forward);
            self.mov(3, 0);
            self.block(Bytes::Move, false, bulk);
            self.here(done);
        }
    }
    fn block(&mut self, kind: Bytes, backward: bool, bulk: bool) {
        let fill = kind == Bytes::Fill;
        // Keep fixed-size structure copies compact. For the variable-size
        // memory intrinsics, overlap cannot clobber a later source in this
        // group: all eight vectors are loaded before the first store.
        let mut bulk_done = None;
        if bulk {
            self.emit(0xf102405f);
            let short = self.hole(0x54000003);
            if backward {
                // Align the descending stores while preserving a short
                // unaligned suffix. Delay its write until all loads finish.
                self.mov(8, 3);
                self.code(&[0x3cdf0038, 0x92400c69, 0xcb090042, 0xcb090021, 0xcb090063]);
            } else {
                // Keep the leading bytes until the bulk copy is complete.
                // The first aligned store may overlap the unaligned head.
                if !fill {
                    self.emit(0x3dc00038);
                }
                self.code(&[0xcb0303e9, 0x92400d29, 0x8b090063, 0xcb090042]);
                if !fill {
                    self.emit(0x8b090021);
                }
            }
            // Preserve the final 128 bytes in registers. A partial block
            // at the end may overlap the preceding store, including for
            // memmove. Never read past either end of the source.
            if backward {
                self.code(&[0xcb020026, 0xcb020067]); // x6=src, x7=dst
                self.add(2, 2, -128);
            } else {
                self.add(2, 2, -128);
                if !fill {
                    self.emit(0x8b020026);
                }
                self.emit(0x8b020067);
            }
            if kind == Bytes::Move {
                self.code(&[0xad4044d0, 0xad414cd2, 0xad4254d4, 0xad435cd6]);
            }
            let last = self.hole(0xb4000002);
            let start = self.pos();
            if backward {
                self.code(&[0xad7f1c26, 0xad7e1424, 0xad7d0c22, 0xadfc0420]);
                self.code(&[0xad3f1c66, 0xad3e1464, 0xad3d0c62, 0xadbc0460]);
            } else if fill {
                self.code(&[0xad000060, 0xad010060, 0xad020060, 0xad030060, 0x91020063]);
            } else if kind == Bytes::Copy {
                self.code(&[
                    0xad400420, 0xad410c22, 0xad000460, 0xad010c62, 0xad421424, 0xad431c26,
                    0x91020021, 0xad021464, 0xad031c66, 0x91020063,
                ]);
            } else {
                self.code(&[0xad431c26, 0xad421424, 0xad410c22, 0xacc40420]);
                self.code(&[0xad031c66, 0xad021464, 0xad010c62, 0xac840460]);
            }
            self.emit(0xf1020042); // subs x2,x2,#128
            self.back(0x54000008, start); // b.hi
            self.here(last);
            if fill {
                self.code(&[0xad0000e0, 0xad0100e0, 0xad0200e0, 0xad0300e0]);
            } else {
                if kind == Bytes::Copy {
                    self.code(&[0xad4044d0, 0xad414cd2, 0xad4254d4, 0xad435cd6]);
                }
                self.code(&[0xad0044f0, 0xad014cf2, 0xad0254f4, 0xad035cf6]);
            }
            if backward {
                self.emit(0x3c9f0118);
            } else {
                self.emit(if fill { 0x3d800000 } else { 0x3d800018 });
            }
            bulk_done = Some(self.hole(0x14000000));
            self.here(short);
        }
        self.emit(0xf100805f); // cmp x2,#32
        let tail = self.hole(0x54000003);
        let start = self.pos();
        if fill {
            self.emit(0xac810060);
        } else if backward {
            self.code(&[0xadff0420, 0xadbf0460]);
        } else {
            self.code(&[0xacc10420, 0xac810460]);
        }
        self.code(&[0xd1008042, 0xf100805f]);
        self.back(0x54000002, start);
        self.here(tail);
        if bulk && !fill {
            if backward {
                self.code(&[0xcb020021, 0xcb020063]);
            }
            self.small_move();
            if let Some(p) = bulk_done {
                self.here(p);
            }
            return;
        }
        if bulk {
            self.emit(0xf100405f);
            let small = self.hole(0x54000003);
            if fill {
                self.emit(0x3c810460);
            } else if backward {
                self.code(&[0x3cdf0c20, 0x3c9f0c60]);
            } else {
                self.code(&[0x3cc10420, 0x3c810460]);
            }
            self.add(2, 2, -16);
            self.here(small);
        }
        let done = self.hole(0xb4000002);
        let start = self.pos();
        if fill {
            self.emit(0x38001461);
        } else if backward {
            self.code(&[0x385ffc24, 0x381ffc64]);
        } else {
            self.code(&[0x38401424, 0x38001464]);
        }
        self.add(2, 2, -1);
        self.back(0xb5000002, start);
        self.here(done);
        if let Some(p) = bulk_done {
            self.here(p)
        }
    }
    // Align each load so that reading through the terminator never enters
    // the following page. SHRN collects four bits per byte in address order.
    fn string_length(&mut self) {
        const ZEROES: &[u32] = &[0x4e209800, 0x0f0c8400, 0x9e660005];
        self.mov(4, 0);
        self.emit(0x927cec03); // x3 = floor(s, 16)
        let head = self.pos();
        self.code(&[0x3dc00060, 0xd37ef486]); // q0 = *x3, x6 = x4 << 2
        self.code(ZEROES);
        self.emit(0x9ac624a5); // discard bytes preceding s
        let first = self.hole(0xb5000005);
        self.add(3, 3, 16);
        self.mov(4, 3);
        self.emit(0xf240147f);
        self.back(0x54000001, head);
        let block = self.pos();
        self.code(&[0xad410c62, 0xacc20460]);
        // Three UMINP instructions reduce each four-byte group to its minimum.
        self.code(&[0x6e21ac00, 0x6e23ac42, 0x6e22ac00]);
        self.code(ZEROES);
        self.back(0xb4000005, block);
        self.add(3, 3, -64);
        self.code(&[0xdac000a5, 0xdac010a5, 0x927e0ca5]); // ctz(x5) & 60
        self.code(&[0x8b050064, 0xbd400080]); // x4 = group, s0 = *x4
        self.code(ZEROES);
        self.here(first);
        self.code(&[0xcb000080, 0xdac000a5, 0xdac010a5, 0x8b450800]);
    }
    // A partial block of 4..31 bytes is the union of two equal-width
    // loads. The ranges can overlap but neither crosses an object edge.
    fn small_move(&mut self) {
        let mut exits = [0; 3];
        for (i, (n, head, last, out, tail)) in [
            (16, 0x3dc00020, 0x3ce46821, 0x3d800060, 0x3ca46861),
            (8, 0xfd400020, 0xfc646821, 0xfd000060, 0xfc246861),
            (4, 0xbd400020, 0xbc646821, 0xbd000060, 0xbc246861),
        ]
        .into_iter()
        .enumerate()
        {
            self.emit(0xf100005f | n << 10);
            let small = self.hole(0x54000003);
            self.add(4, 2, -i64::from(n));
            self.code(&[head, last, out, tail]);
            exits[i] = self.hole(0x14000000);
            self.here(small);
        }
        let done = self.hole(0xb4000002);
        self.add(4, 2, -1);
        self.code(&[
            0xd341fc45, // lsr x5,x2,#1
            0x39400028, 0x38646826, 0x38656827, // first, last, middle
            0x39000068, 0x38246866, 0x38256867,
        ]);
        for p in exits {
            self.here(p);
        }
        self.here(done);
    }
    pub(super) fn bytes(&mut self, op: Bytes) {
        if op == Bytes::Length {
            self.string_length();
        } else {
            if matches!(op, Bytes::Compare | Bytes::Find) {
                let find = op == Bytes::Find;
                self.mov(3, 0);
                self.imm(0, 0);
                if find {
                    self.emit(0x12001c21);
                }
                // Each byte of the reduction identifies one group of
                // eight consecutive input bytes. Retain order so the
                // lowest set bit locates the first nonempty group.
                if find {
                    self.emit(0x4e010c20);
                } // dup v0.16b,w1
                self.emit(0xf101005f);
                let small = self.hole(0x54000003);
                let block = self.pos();
                self.code(&[0xad400861, 0xad411063]); // q1..q4
                if find {
                    self.code(&[0x6e208c21, 0x6e208c42, 0x6e208c63, 0x6e208c84]);
                } else {
                    self.code(&[0xad404430, 0xad414c32]); // q16..q19
                    self.code(&[0x6e301c21, 0x6e311c42, 0x6e321c63, 0x6e331c84]);
                }
                self.code(&[0x6e22a421, 0x6e24a463, 0x6e23a421, 0x6e21a421, 0x9e660025]);
                let hit = self.hole(0xb5000005);
                if !find {
                    self.add(1, 1, 64);
                }
                self.add(3, 3, 64);
                self.code(&[0xd1010042, 0xf101005f]);
                self.back(0x54000002, block);
                self.here(small);
                self.emit(0xf100205f);
                let short = self.hole(0x54000003);
                let chunk = self.pos();
                if find {
                    self.code(&[0xfd400061, 0x2e208c21, 0x9e660024]);
                } else {
                    self.code(&[0xf9400066, 0xf9400027, 0xca0700c4]);
                }
                let eight = self.hole(0xb5000004);
                if !find {
                    self.add(1, 1, 8);
                }
                self.add(3, 3, 8);
                self.add(2, 2, -8);
                self.emit(0xf100205f);
                self.back(0x54000002, chunk);
                self.here(short);
                let empty = self.hole(0xb4000002);
                let start = self.pos();
                self.emit(0x38401465);
                if find {
                    self.emit(0x6b0100bf);
                } else {
                    self.code(&[0x38401424, 0x6b0400bf]);
                }
                let found = self.hole(if find { 0x54000000 } else { 0x54000001 });
                self.add(2, 2, -1);
                self.back(0xb5000002, start);
                let done = self.hole(0x14000000);
                self.here(found);
                if find {
                    self.add(0, 3, -1);
                } else {
                    self.emit(0xcb0400a0);
                }
                let end = self.hole(0x14000000);
                self.here(hit);
                self.code(&[0xdac000a5, 0xdac010a5, 0x927d08a5]); // ctz(x5) & 56
                if find {
                    self.code(&[0xfc656861, 0x2e208c21, 0x9e660024, 0x8b050063]);
                } else {
                    self.code(&[0xf8656866, 0xf8656827, 0xca0700c4]);
                }
                self.here(eight);
                self.code(&[0xdac00084, 0xdac01084]); // ctz(x4)
                if find {
                    self.emit(0x8b440c60); // x0=x3+(x4>>3)
                } else {
                    self.code(&[
                        0x927d0884, 0x9ac424c6, 0x9ac424e7, 0x92401cc6, 0x92401ce7, 0xcb0700c0,
                    ]);
                }
                self.here(done);
                self.here(empty);
                self.here(end);
            } else if op == Bytes::Copy {
                self.mov(3, 0);
                self.block(Bytes::Copy, false, true);
            } else {
                self.transfer(op == Bytes::Fill, true);
            }
        }
    }
    pub(super) fn tls(&mut self) {
        self.pop(0);
        self.emit(0xf100427f); // cmp x19, #16
        let main = self.hole(0x54000000);
        self.mem(true, K::UL, 1, 19, 0);
        self.mem(true, K::UL, 0, 0, -8);
        self.emit(0x8b010000); // add x0,x0,x1
        self.here(main);
        self.push(0);
    }
    pub(super) fn vla(&mut self, op: Op, slot: usize) {
        let at = -(slot as i64);
        match op {
            StackAlloc(_) => {
                self.pop(0);
                self.mem(false, K::UL, 0, 29, at + 8);
                self.add(1, 0, 15);
                self.code(&[0x927cec21, 0xcb2163ff]);
                self.mov(0, 31);
                self.mem(false, K::UL, 0, 29, at);
            }
            StackFree(_) => {
                self.mem(true, K::UL, 0, 29, at);
                self.mem(true, K::UL, 1, 29, at + 8);
                self.add(1, 1, 15);
                self.code(&[0x927cec21, 0x8b21601f]);
            }
            _ => {
                self.mem(true, K::UL, 0, 29, at);
                self.mem(true, K::UL, 2, 29, at + 8);
                self.imm(1, 0);
                self.move_bytes(true);
            }
        }
    }
    pub(super) fn atomic(&mut self, a: A) {
        let k = match a {
            A::CompilerFence => return,
            A::Fence => {
                self.emit(0xd5033bbf);
                return;
            }
            A::Lock => {
                self.address(0, 0, false);
                self.imm(1, 1);
                let start = self.pos();
                self.emit(0x085ffc03);
                self.back(0x35000003, start);
                self.emit(0x0804fc01);
                self.back(0x35000004, start);
                return;
            }
            A::Unlock => {
                self.address(0, 0, false);
                self.emit(0x089ffc1f);
                return;
            }
            A::Load(k) => {
                self.pop(0);
                self.emit(0x08dffc00 | k.size().trailing_zeros() << 30);
                self.normalize(k, 0);
                self.push(0);
                return;
            }
            A::Compare(k) => {
                self.pop(2);
                self.pop(1);
                self.pop(0);
                self.mem(true, k, 5, 1, 0);
                k
            }
            A::Exchange(k) | A::Store(k) => {
                self.pop(1);
                self.pop(0);
                k
            }
            A::FetchAdd(k, _) => {
                self.pop(2);
                self.pop(0);
                k
            }
        };
        // Paired acquire/release exclusives work on baseline Armv8-A.
        let size = k.size().trailing_zeros() << 30;
        let start = self.pos();
        self.emit(0x085ffc03 | size);
        self.normalize(k, 3);
        if matches!(a, A::Compare(_)) {
            self.emit(0xeb05007f);
            let failed = self.hole(0x54000001);
            self.emit(0x0804fc02 | size);
            self.back(0x35000004, start);
            self.imm(0, 1);
            let done = self.hole(0x14000000);
            self.here(failed);
            self.emit(0xd5033f5f);
            self.mem(false, k, 3, 1, 0);
            self.imm(0, 0);
            self.here(done);
            self.push(0);
        } else {
            if matches!(a, A::FetchAdd(..)) {
                self.emit(0x8b020061);
                self.normalize(k, 1);
            }
            self.emit(0x0804fc01 | size);
            self.back(0x35000004, start);
            self.push(if matches!(a, A::Exchange(_) | A::FetchAdd(_, true)) {
                3
            } else {
                1
            });
        }
    }
}
