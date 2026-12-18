//! x86-64 atomic operations. Naturally aligned scalar loads use MOV.
//! XCHG with memory has implicit LOCK semantics. Aggregate operations
//! share the first reserved word of the executable's writable segment.
use super::*;
impl Encoder {
    fn atomic_width(&mut self, k: K) {
        match k.size() {
            2 => self.raw(&[0x66]),
            8 => self.raw(&[0x48]),
            _ => {}
        }
    }
    fn raw_float(&mut self, k: K) {
        if k == K::F {
            self.raw(&[
                0x66, 0x48, 0x0f, 0x6e, 0xc0, 0xf2, 0x0f, 0x5a, 0xc0, 0x66, 0x0f, 0x7e, 0xc0,
            ]);
        }
    }
    pub(super) fn atomic(&mut self, a: A) {
        match a {
            A::CompilerFence => {}
            A::Fence => self.raw(&[0x0f, 0xae, 0xf0]),
            A::Load(k) => {
                self.raw(&[0x58]);
                self.load(k, None);
                self.raw(&[0x50]);
            }
            A::Store(k) | A::Exchange(k) => {
                self.raw(&[0x58, 0x59]);
                if matches!(a, A::Store(_)) {
                    self.raw(&[0x50]);
                }
                self.raw_float(k);
                self.atomic_width(k);
                self.raw(&[if k.size() == 1 { 0x86 } else { 0x87 }, 1]);
                if matches!(a, A::Exchange(_)) {
                    if k == K::F {
                        self.raw(&[
                            0x66, 0x0f, 0x6e, 0xc0, 0xf3, 0x0f, 0x5a, 0xc0, 0x66, 0x48, 0x0f, 0x7e,
                            0xc0,
                        ]);
                    } else {
                        self.normalize(k);
                    }
                    self.raw(&[0x50]);
                }
            }
            A::Compare(k) => {
                self.raw(&[0x58, 0x5e, 0x5f]);
                self.raw_float(k);
                self.raw(&[0x48, 0x89, 0xc2]);
                self.atomic_width(k);
                self.raw(&[if k.size() == 1 { 0x8a } else { 0x8b }, 6, 0xf0]);
                self.atomic_width(k);
                self.raw(&[
                    0x0f,
                    if k.size() == 1 { 0xb0 } else { 0xb1 },
                    0x17,
                    0x74,
                    if matches!(k.size(), 2 | 8) { 3 } else { 2 },
                ]);
                self.atomic_width(k);
                self.raw(&[
                    if k.size() == 1 { 0x88 } else { 0x89 },
                    6,
                    0x0f,
                    0x94,
                    0xc0,
                    0x0f,
                    0xb6,
                    0xc0,
                    0x50,
                ]);
            }
            A::FetchAdd(k, post) => {
                self.raw(&[0x58, 0x59]);
                if !post {
                    self.raw(&[0x48, 0x89, 0xc2]);
                }
                self.raw(&[0xf0]);
                self.atomic_width(k);
                self.raw(&[0x0f, if k.size() == 1 { 0xc0 } else { 0xc1 }, 1]);
                if !post {
                    self.raw(&[0x48, 1, 0xd0]);
                }
                self.normalize(k);
                self.raw(&[0x50]);
            }
            A::Lock => {
                self.global(0);
                self.raw(&[
                    0xb1, 1, 0x86, 8, 0x84, 0xc9, 0x74, 4, 0xf3, 0x90, 0xeb, 0xf4,
                ]);
            }
            A::Unlock => {
                self.global(0);
                self.raw(&[0x31, 0xc9, 0x86, 8]);
            }
        }
    }
}
