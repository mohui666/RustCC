//! Lower counted byte-array loops whose only memory reference is a known
//! global. Locals cannot alias the array. The frontend creates private
//! labels for the test, step and body, so no outside branch enters them.
use super::*;
use crate::compiler::ir::Op;

impl Encoder {
    pub(super) fn indexed_loop(&mut self, ops: &[Op]) -> Option<usize> {
        let [
            Label(head),
            Local(index, K::U),
            Kst(bound),
            Bin(B::Lt, K::U),
            Jz(end),
            Jump(body),
            Label(step),
            rest @ ..,
        ] = ops
        else {
            return None;
        };
        let bound = u32::try_from(*bound).ok()?;
        let (stride, code) = match rest {
            [Update(n, K::U, 1), tail @ ..] if n == index => (None, tail),
            [
                Addr(n),
                Dup,
                Load(K::U),
                Local(delta, K::U),
                Bin(B::Add, K::U),
                Store(K::U),
                Pop,
                tail @ ..,
            ] if n == index && delta != index => (Some(*delta), tail),
            _ => return None,
        };
        let [Jump(back), Label(entry), code @ ..] = code else {
            return None;
        };
        if head != back || body != entry {
            return None;
        }
        enum Action {
            Fill(u8),
            CountZero(usize),
        }
        let (action, base, tail) = match code {
            [
                Global(base),
                Local(n, K::U),
                Bin(B::Add, K::UL),
                Kst(value),
                Store(K::U8 | K::I8),
                Pop,
                tail @ ..,
            ] if n == index => (Action::Fill(*value as u8), base, tail),
            [
                Addr(sum),
                Dup,
                Load(K::U),
                Global(base),
                Local(n, K::U),
                Bin(B::Add, K::UL),
                Load(K::U8 | K::I8),
                Kst(0),
                Bin(B::Eq, K::UL),
                Cast(K::I, K::U),
                Bin(B::Add, K::U),
                Store(K::U),
                Pop,
                tail @ ..,
            ] if n == index && sum != index && Some(*sum) != stride => {
                (Action::CountZero(*sum), base, tail)
            }
            _ => return None,
        };
        let [Jump(next), Label(exit), ..] = tail else {
            return None;
        };
        if step != next || exit != end {
            return None;
        }
        // RDI = base, EAX = index, ECX = stride, EDX = accumulator.
        self.global(*base);
        self.raw(&[0x48, 0x89, 0xc7]);
        if let Some(slot) = stride {
            self.load(K::U, Some(slot));
            self.raw(&[0x89, 0xc1]);
        }
        if let Action::CountZero(slot) = action {
            self.load(K::U, Some(slot));
            self.raw(&[0x89, 0xc2]);
        }
        self.load(K::U, Some(*index));
        self.raw(&[0x3d]);
        self.int(bound as i32);
        self.raw(&[0x0f, 0x83]);
        let done = self.hole();
        if let (None, Action::Fill(value)) = (stride, &action) {
            // Fill the entire nonempty interval with REP STOSB.
            self.raw(&[0x48, 0x01, 0xc7, 0xb9]);
            self.int(bound as i32);
            self.raw(&[0x29, 0xc1, 0xb0, *value, 0xf3, 0xaa, 0xb8]);
            self.int(bound as i32);
        } else {
            let mut no_tail = None;
            if stride.is_none() && bound >= 16 {
                // Count zero bytes in complete SSE2 blocks. Each comparison
                // produces 0xff for a match. Subtract from zero, then sum
                // unsigned byte distances into two 64-bit accumulators.
                self.raw(&[0x3d]);
                self.int((bound - 16) as i32);
                self.raw(&[0x0f, 0x87]);
                let short = self.hole();
                self.raw(&[0x66, 0x0f, 0xef, 0xc0, 0x66, 0x0f, 0xef, 0xdb]);
                let block = self.bytes.len();
                self.raw(&[
                    0xf3, 0x0f, 0x6f, 0x0c, 0x07, // movdqu xmm1, [rdi+rax]
                    0x66, 0x0f, 0x74, 0xc8, // pcmpeqb xmm1,xmm0
                    0x66, 0x0f, 0xef, 0xd2, // pxor xmm2,xmm2
                    0x66, 0x0f, 0xf8, 0xd1, // psubb xmm2,xmm1
                    0x66, 0x0f, 0xf6, 0xd0, // psadbw xmm2,xmm0
                    0x66, 0x0f, 0xd4, 0xda, // paddq xmm3,xmm2
                    0x83, 0xc0, 16, 0x3d,
                ]);
                self.int((bound - 16) as i32);
                self.raw(&[0x0f, 0x86]);
                let again = self.hole();
                self.patch(again, block);
                self.raw(&[
                    0x0f, 0x12, 0xcb, // movhlps xmm1,xmm3
                    0x66, 0x0f, 0xd4, 0xd9, // paddq xmm3,xmm1
                    0x66, 0x0f, 0x7e, 0xd9, // movd ecx,xmm3
                    0x01, 0xca, 0x3d,
                ]);
                self.int(bound as i32);
                self.raw(&[0x0f, 0x83]);
                no_tail = Some(self.hole());
                self.here(short);
            }
            let begin = self.bytes.len();
            match action {
                Action::Fill(value) => self.raw(&[0xc6, 0x04, 0x07, value]),
                // cmp byte [rdi+rax],1; adc edx,0
                Action::CountZero(_) => self.raw(&[0x80, 0x3c, 0x07, 1, 0x83, 0xd2, 0]),
            }
            self.raw(if stride.is_some() {
                &[0x01, 0xc8]
            } else {
                &[0xff, 0xc0]
            });
            self.raw(&[0x3d]);
            self.int(bound as i32);
            self.raw(&[0x0f, 0x82]);
            let repeat = self.hole();
            self.patch(repeat, begin);
            if let Some(skip) = no_tail {
                self.here(skip);
            }
        }
        self.here(done);
        self.raw(&[0x89]);
        self.frame_offset(*index);
        if let Action::CountZero(slot) = action {
            self.raw(&[0x89, 0xd0, 0x89]);
            self.frame_offset(slot);
        }
        Some(ops.len() - tail.len() + 1)
    }
}
