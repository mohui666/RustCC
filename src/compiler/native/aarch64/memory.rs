use super::super::super::ir::Op;
use super::*;

pub(super) fn load_encoding(k: K) -> u32 {
    match k {
        K::I8 => 0x39800000,
        K::U8 => 0x39400000,
        K::I16 => 0x79800000,
        K::U16 => 0x79400000,
        K::I => 0xb9800000,
        K::U | K::F => 0xb9400000,
        _ => 0xf9400000,
    }
}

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
        self.raw_memory(load, k, r, base, off);
    }
    pub(super) fn raw_memory(&mut self, load: bool, k: K, r: u32, base: u32, off: i64) {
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
            load_encoding(k)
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
    pub(super) fn fixed_size(&mut self, n: usize, dst: u32, src: Option<u32>) -> bool {
        let fill = src.is_none();
        if n == 0 {
            return true;
        }
        if n > FIXED_BYTES {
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
                self.emit(chunk(i) | 0x00400000 | src.unwrap() << 5);
            }
        }
        for i in 0..count {
            self.emit(chunk(i) | dst << 5);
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
            // At least one byte remains after alignment and reserving the suffix.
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
            let start = self.pos();
            if backward {
                self.code(&[0xad7f1c26, 0xad7e1424, 0xad7d0c22, 0xadfc0420]);
                self.code(&[0xad3f1c66, 0xad3e1464, 0xad3d0c62, 0xadbc0460]);
            } else if fill {
                self.code(&[0xad000060, 0xad010060, 0xad020060, 0xad030060, 0x91020063]);
            } else {
                self.code(&[0xad431c26, 0xad421424, 0xad410c22, 0xacc40420]);
                self.code(&[0xad031c66, 0xad021464, 0xad010c62, 0xac840460]);
            }
            self.emit(0xf1020042); // subs x2,x2,#128
            self.back(0x54000008, start); // b.hi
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
        if bulk {
            if backward {
                self.code(&[0xcb020021, 0xcb020063]);
            }
            self.small_move(fill);
            if let Some(p) = bulk_done {
                self.here(p);
            }
            return;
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
    }
    // Keep sentinel loads inside the current page. SHRN collects four
    // bits per byte in address order.
    fn string_length(&mut self) {
        const ZEROES: &[u32] = &[0x4e209800, 0x0f0c8400, 0x9e660005];
        self.mov(4, 0);
        // A 32-byte unaligned head is safe inside one 4 KiB page.
        // Near a page boundary use the aligned path from the first byte.
        self.code(&[0x92402c06, 0xf13f80df]);
        let last = self.hole(0x54000008);
        self.code(&[
            0xad400400, 0x4e209800, 0x4e209821, 0x0f0c8400, 0x0f0c8421, 0x9e660005, 0x9e660026,
            0xf10000bf, 0x9a8610a5, 0x9a9f17e6,
        ]);
        let longer = self.hole(0xb4000005);
        self.code(&[0xd37cecc6, 0xdac000a5, 0xdac010a5, 0x8b4508c0]);
        let exit = self.hole(0x14000000);
        self.here(longer);
        self.add(4, 4, 32);
        self.here(last);
        self.emit(0x927cec83); // x3 = floor(x4, 16)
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
        self.here(exit);
    }
    // A partial block of 4..31 bytes is the union of two equal-width
    // loads. The ranges can overlap but neither crosses an object edge.
    fn small_move(&mut self, fill: bool) {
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
            if fill {
                self.code(&[out, tail & !1]);
            } else {
                self.code(&[head, last, out, tail]);
            }
            exits[i] = self.hole(0x14000000);
            self.here(small);
        }
        let done = self.hole(0xb4000002);
        self.add(4, 2, -1);
        if fill {
            // Counted fills keep the exclusive upper bound in x5.
            self.code(&[0xd341fc46, 0x39000061, 0x38246861, 0x38266861]);
        } else {
            self.code(&[
                0xd341fc45, // lsr x5,x2,#1
                0x39400028, 0x38646826, 0x38656827, // first, last, middle
                0x39000068, 0x38246866, 0x38256867,
            ]);
        }
        for p in exits {
            self.here(p);
        }
        self.here(done);
    }
    // Consume x4..x6 before the bulk paths reassign argument registers.
    // Two overlapping words cover 4..15 bytes. A zero XOR may pick
    // either byte, since the result is then zero at every position.
    pub(super) fn compare_short(&mut self) {
        self.emit(0xf10040df); // cmp x6,#16
        let bulk = self.hole(0x54000002);
        self.emit(0x710020df); // cmp w6,#8
        let narrow = self.hole(0x54000003);
        let mut done = None;
        let mut tiny = None;
        for n in [8, 4] {
            if n == 4 {
                self.here(narrow);
                self.emit(0x710010df);
                tiny = Some(self.hole(0x54000003));
            }
            self.add(1, 6, -n);
            let size = if n == 8 { 1 << 30 } else { 0 };
            self.code(&[
                size | 0xb9400082,
                size | 0xb94000a3,
                size | 0xb8616887,
                size | 0xb86168a8,
            ]);
            if n == 8 {
                done = Some(self.hole(0x14000000));
            }
        }
        self.here(done.unwrap());
        let mismatch = self.pos();
        self.code(&[0xeb03005f, 0x9a871042, 0x9a881063, 0xca030041]);
        self.code(&[
            0xdac00021, 0xdac01021, 0x927d0821, 0x9ac12442, 0x9ac12463, 0x92401c42, 0xcb230040,
            0xd65f03c0,
        ]);
        self.here(tiny.unwrap());
        self.imm(0, 0);
        let empty = self.hole(0xb4000006);
        self.code(&[
            0xd341fcc2, 0xd10004c6, 0x39400080, 0x394000a1, 0x38626887, 0x386268a8, 0x38666889,
            0x386668a6, 0xcb060129, 0xeb0800e7, 0x9a8910e7, 0xeb010000, 0x9a871000,
        ]);
        self.here(empty);
        self.emit(0xd65f03c0);
        self.here(bulk);
        self.emit(0xf10400df);
        let many = self.hole(0x54000002);
        // Process two words at once and finish at the object's last byte.
        self.emit(0xd10040c6); // x6 = offset to last window
        let block = self.pos();
        self.code(&[0xa8c11c82, 0xa8c120a3, 0xeb03005f, 0xfa4800e0]); // ldp post-index, cmp, ccmp
        self.back(0x54000001, mismatch);
        self.emit(0xf10040c6); // subs x6,x6,#16
        self.back(0x54000008, block); // b.hi
        self.code(&[0x8b060084, 0x8b0600a5, 0xa9401c82, 0xa94020a3]);
        self.back(0x14000000, mismatch);
        self.here(many);
    }
    pub(super) fn bytes(&mut self, op: Bytes) {
        match op {
            Bytes::Length => self.string_length(),
            Bytes::Compare | Bytes::Find => self.scan(op == Bytes::Find),
            Bytes::Copy => {
                self.mov(3, 0);
                self.block(Bytes::Copy, false, true);
            }
            Bytes::Move | Bytes::Fill => self.transfer(op == Bytes::Fill, true),
        }
    }
    fn scan(&mut self, find: bool) {
        self.mov(3, 0);
        self.imm(0, 0);
        if find {
            self.code(&[0x12001c21, 0x4e010c20]);
        } // unsigned char, dup v0.16b,w1
        // Each byte of the reduction identifies one group of
        // eight consecutive input bytes. Retain order so the
        // lowest set bit locates the first nonempty group.
        // Reserve one whole block before each iteration. Post-indexed
        // loads advance both pointers only after reading the upper half.
        self.emit(0xf1010042); // subs x2,x2,#64
        let small = self.hole(0x54000003);
        let block = self.pos();
        self.code(&[0xad411063, 0xacc20861]); // q3,q4 then q1,q2, x3+=64
        if find {
            self.code(&[0x6e208c21, 0x6e208c42, 0x6e208c63, 0x6e208c84]);
        } else {
            self.code(&[0xad414c32, 0xacc24430]); // q18,q19 then q16,q17, x1+=64
            self.code(&[0x6e301c21, 0x6e311c42, 0x6e321c63, 0x6e331c84]);
        }
        self.code(&[0x6e22a421, 0x6e24a463, 0x6e23a421, 0x6e21a421, 0x9e660025]);
        let hit = self.hole(0xb5000005);
        self.emit(0xf1010042);
        self.back(0x54000002, block);
        self.here(small);
        self.add(2, 2, 64);
        self.emit(0xf100405f);
        let small16 = self.hole(0x54000003);
        let done = self.scan_vectors(find);
        let end = self.hole(0x14000000);
        self.here(small16);
        let mut tails = [0; 2];
        for (i, n) in [8, 4].into_iter().enumerate() {
            self.emit(0xf100005f | n << 10);
            let short = self.hole(0x54000003);
            self.scan_words(find, n);
            tails[i] = self.hole(0x14000000);
            self.here(short);
        }
        let empty = self.hole(0xb4000002);
        self.scan_bytes(find);
        let tiny = self.hole(0x14000000);
        self.here(hit);
        self.code(&[0xdac000a5, 0xdac010a5, 0x927d08a5]); // ctz(x5) & 56
        self.add(5, 5, -64); // relative to the already advanced pointers
        if find {
            self.code(&[0xfc656861, 0x2e208c21, 0x9e660024, 0x8b050063]);
        } else {
            self.code(&[0xf8656866, 0xf8656827, 0xca0700c4]);
        }
        for tail in tails {
            self.here(tail);
        }
        let miss = self.hole(0xb4000004);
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
        self.here(tiny);
        self.here(miss);
    }
    // Examine two 16-byte windows. Advance by at most one window, so
    // the last pair covers the entire suffix without reading past it.
    // SHRN leaves four bits per byte. Select the first nonempty mask
    // and the corresponding base(s) with the same flags.
    fn scan_vectors(&mut self, find: bool) -> usize {
        self.add(2, 2, -16);
        let chunk = self.pos();
        self.imm(5, 16);
        self.code(&[0xf100405f, 0x9a853045]); // x5 = min(x2, 16)
        self.code(&[0x3dc00061, 0x3ce56862]);
        if find {
            self.code(&[0x6e208c21, 0x6e208c42]);
        } else {
            self.code(&[
                0x3dc00023, 0x3ce56824, 0x6e238c21, 0x6e248c42, 0x6e205821, 0x6e205842,
            ]);
        }
        self.code(&[0x0f0c8421, 0x0f0c8442, 0x9e660024, 0x9e660046]);
        if !find {
            self.emit(0x8b050027);
        }
        self.code(&[0xf100009f, 0x9a861084, 0x8b050065, 0x9a851063]);
        if !find {
            self.emit(0x9a871021);
        }
        self.code(&[0xf1004042, 0xfa408880]); // subs, ccmp x4,#0,#0,hi
        self.back(0x54000000, chunk);
        let done = self.hole(0xb4000004);
        self.code(&[0xdac00084, 0xdac01084]);
        if find {
            self.emit(0x8b440860);
        } else {
            self.code(&[0xd342fc84, 0x38646865, 0x38646826, 0xcb0600a0]);
        }
        done
    }
    // For 4..15 bytes the first and last words cover the entire range.
    // A match in the first word always precedes any new match in the last.
    fn scan_words(&mut self, find: bool, n: u32) {
        self.add(5, 2, -i64::from(n));
        let size = if n == 8 { 0x40000000 } else { 0 };
        if find {
            self.code(&[size | 0xbd400061, size | 0xbc656862, 0x2e208c21, 0x2e208c42]);
            if n == 8 {
                self.code(&[0x9e660024, 0x9e660046]);
            } else {
                self.code(&[0x1e260024, 0x1e260046]);
            }
            self.code(&[0xf100009f, 0x9a861084, 0x8b050065, 0x9a851063]);
        } else {
            self.code(&[
                size | 0xb9400066,
                size | 0xb9400027,
                size | 0xb8656868,
                size | 0xb8656829,
                0xeb0700df,
                0x9a8810c6,
                0x9a8910e7,
                0xca0700c4,
            ]);
        }
    }
    // For 1..3 bytes select the first match or unsigned-byte difference
    // from the last, middle and first bytes, in that order.
    fn scan_bytes(&mut self, find: bool) {
        self.emit(0xd341fc44);
        self.add(2, 2, -1);
        self.code(&[0x39400065, 0x38646866, 0x38626867]);
        if find {
            self.code(&[
                0x6b0100ff, 0x8b020062, 0x9a800040, 0x6b0100df, 0x8b040064, 0x9a800080, 0x6b0100bf,
                0x9a800060,
            ]);
        } else {
            self.code(&[
                0x38626828, 0xcb0800e0, 0x38646828, 0xeb0800c6, 0x9a8010c0, 0x39400028, 0xeb0800a5,
                0x9a8010a0,
            ]);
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
