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
