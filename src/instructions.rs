//! Single-word instruction set. See the README for the bit layout and semantics.
use crate::{Cpu, Instruction, InstructionExecutionError, Nop, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Register {
    A = 0,
    B = 1,
    C = 2,
    S = 3,
    PC = 4,
    SP = 5,
}

impl Register {
    fn read(self, cpu: &Cpu) -> Word {
        match self {
            Self::A => cpu.a,
            Self::B => cpu.b,
            Self::C => cpu.c,
            Self::S => cpu.s,
            Self::PC => cpu.pc,
            Self::SP => cpu.sp,
        }
    }
    fn write(self, cpu: &mut Cpu, value: Word) {
        match self {
            Self::A => cpu.a = value,
            Self::B => cpu.b = value,
            Self::C => cpu.c = value,
            Self::S => cpu.s = value,
            Self::PC => cpu.pc = value,
            Self::SP => cpu.sp = value,
        }
    }
    fn from_bits(bits: Word) -> Result<Self, DecodeError> {
        match bits {
            0 => Ok(Self::A),
            1 => Ok(Self::B),
            2 => Ok(Self::C),
            3 => Ok(Self::S),
            4 => Ok(Self::PC),
            5 => Ok(Self::SP),
            _ => Err(DecodeError::InvalidRegister),
        }
    }
}

fn advance(cpu: &mut Cpu) {
    cpu.pc = cpu.pc.wrapping_add(1);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveImmediate {
    pub dst: Register,
    pub value: Word,
}
impl Instruction for MoveImmediate {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let mut next = cpu.clone();
        self.dst.write(&mut next, self.value);
        advance(&mut next);
        Ok(next)
    }
}

macro_rules! binary_instruction {
    ($name:ident, $operation:expr) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            pub dst: Register,
            pub src: Register,
        }
        impl Instruction for $name {
            fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
                let value = $operation(self.dst.read(cpu), self.src.read(cpu));
                let mut next = cpu.clone();
                self.dst.write(&mut next, value);
                advance(&mut next);
                Ok(next)
            }
        }
    };
}
binary_instruction!(Move, |_: Word, src: Word| src);
binary_instruction!(And, |dst: Word, src: Word| dst & src);
binary_instruction!(Or, |dst: Word, src: Word| dst | src);
binary_instruction!(Xor, |dst: Word, src: Word| dst ^ src);
// Logical shifts discard bits; counts >= 32 yield zero. Rotates use count modulo 32.
binary_instruction!(ShiftLeft, |dst: Word, src: Word| dst.checked_shl(src).unwrap_or(0));
binary_instruction!(ShiftRight, |dst: Word, src: Word| dst.checked_shr(src).unwrap_or(0));
binary_instruction!(RotateLeft, |dst: Word, src: Word| dst.rotate_left(src));
binary_instruction!(RotateRight, |dst: Word, src: Word| dst.rotate_right(src));

/// Bit 1 of S records unsigned arithmetic overflow or underflow.
pub const OVERFLOW_FLAG: Word = 2;
/// S bit 2 enables interrupt entry at instruction boundaries.
pub const INTERRUPT_FLAG: Word = 4;

macro_rules! checked_arithmetic {
    ($name:ident, $method:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name { pub dst: Register, pub src: Register }
        impl Instruction for $name {
            fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
                let value = self.dst.read(cpu).$method(self.src.read(cpu));
                let mut next = cpu.clone();
                match value {
                    Some(value) => {
                        self.dst.write(&mut next, value);
                        // S is writable; successful arithmetic clears its overflow bit.
                        next.s &= !OVERFLOW_FLAG;
                        advance(&mut next);
                        Ok(next)
                    }
                    None => {
                        next.s |= OVERFLOW_FLAG;
                        advance(&mut next);
                        Err(InstructionExecutionError::ArithmeticOverflow(Box::new(next)))
                    }
                }
            }
        }
    };
}
checked_arithmetic!(Add, checked_add);
checked_arithmetic!(Subtract, checked_sub);
checked_arithmetic!(Multiply, checked_mul);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Divide { pub dst: Register, pub src: Register }
impl Instruction for Divide {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let divisor = self.src.read(cpu);
        if divisor == 0 { return Err(InstructionExecutionError::DivisionByZero); }
        let value = self.dst.read(cpu) / divisor;
        let mut next = cpu.clone();
        self.dst.write(&mut next, value);
        next.s &= !OVERFLOW_FLAG;
        advance(&mut next);
        Ok(next)
    }
}

/// Load a word from the address held in `src` into `dst`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    pub dst: Register,
    pub src: Register,
}
impl Instruction for Load {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let mut next = cpu.clone();
        let value = next
            .memory
            .read_consuming(self.src.read(cpu))
            .map_err(InstructionExecutionError::MemoryAccess)?;
        self.dst.write(&mut next, value);
        advance(&mut next);
        Ok(next)
    }
}

/// Store `src` at the address held in `dst`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Store {
    pub dst: Register,
    pub src: Register,
}
impl Instruction for Store {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let mut next = cpu.clone();
        next.memory
            .write(self.dst.read(cpu), self.src.read(cpu))
            .map_err(InstructionExecutionError::MemoryAccess)?;
        advance(&mut next);
        Ok(next)
    }
}

/// CMP updates only the equality flag, bit 0 of S.
pub const EQUAL_FLAG: Word = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compare { pub dst: Register, pub src: Register }
impl Instruction for Compare {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let equal = self.dst.read(cpu) == self.src.read(cpu);
        let mut next = cpu.clone();
        next.s = (cpu.s & !EQUAL_FLAG) | if equal { EQUAL_FLAG } else { 0 };
        advance(&mut next);
        Ok(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpCondition { Always, Equal, NotEqual, Overflow }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jump { pub target: Word, pub condition: JumpCondition }
impl Instruction for Jump {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let equal = cpu.s & EQUAL_FLAG != 0;
        let taken = match self.condition { JumpCondition::Always => true, JumpCondition::Equal => equal, JumpCondition::NotEqual => !equal, JumpCondition::Overflow => cpu.s & OVERFLOW_FLAG != 0 };
        let mut next = cpu.clone();
        if taken {
            if self.target >= crate::MEMORY_WORDS as Word {
                return Err(InstructionExecutionError::MemoryAccess(crate::MemoryAccessError { address: self.target }));
            }
            next.pc = self.target;
        } else { advance(&mut next); }
        Ok(next)
    }
}

fn check_stack(cpu: &Cpu, push: bool) -> Result<(), InstructionExecutionError> {
    use crate::{STACK_BOTTOM, STACK_TOP};
    if !cpu.stack_enabled() { return Err(InstructionExecutionError::StackDisabled); }
    if !(STACK_BOTTOM..=STACK_TOP).contains(&cpu.sp) { return Err(InstructionExecutionError::InvalidStackPointer(cpu.sp)); }
    if push && cpu.sp == STACK_BOTTOM { return Err(InstructionExecutionError::StackOverflow); }
    if !push && cpu.sp == STACK_TOP { return Err(InstructionExecutionError::StackUnderflow); }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Push { pub reg: Register }
impl Instruction for Push {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        check_stack(cpu, true)?;
        let value = self.reg.read(cpu);
        let mut next = cpu.clone();
        next.sp -= 1;
        next.memory.write(next.sp, value).map_err(InstructionExecutionError::MemoryAccess)?;
        advance(&mut next);
        Ok(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pop { pub reg: Register }
impl Instruction for Pop {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        check_stack(cpu, false)?;
        let mut next = cpu.clone();
        let value = next.memory.read_consuming(cpu.sp).map_err(InstructionExecutionError::MemoryAccess)?;
        next.sp += 1;
        self.reg.write(&mut next, value);
        advance(&mut next);
        Ok(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call { pub target: Word }
impl Instruction for Call {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        check_stack(cpu, true)?;
        if self.target >= crate::MEMORY_WORDS as Word { return Err(InstructionExecutionError::MemoryAccess(crate::MemoryAccessError { address: self.target })); }
        let mut next = cpu.clone();
        next.sp -= 1;
        next.memory.write(next.sp, cpu.pc.wrapping_add(1)).map_err(InstructionExecutionError::MemoryAccess)?;
        next.pc = self.target;
        Ok(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ret;
impl Instruction for Ret {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        check_stack(cpu, false)?;
        let mut next = cpu.clone();
        let target = next.memory.read_consuming(cpu.sp).map_err(InstructionExecutionError::MemoryAccess)?;
        if target >= crate::MEMORY_WORDS as Word { return Err(InstructionExecutionError::InvalidReturnAddress(target)); }
        next.sp += 1;
        next.pc = target;
        Ok(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodedInstruction {
    Nop,
    Halt,
    MoveImmediate(MoveImmediate),
    Move(Move),
    Add(Add),
    Subtract(Subtract),
    Multiply(Multiply),
    Divide(Divide),
    ShiftLeft(ShiftLeft),
    ShiftRight(ShiftRight),
    RotateLeft(RotateLeft),
    RotateRight(RotateRight),
    Load(Load),
    Store(Store),
    Compare(Compare),
    And(And),
    Or(Or),
    Xor(Xor),
    Jump(Jump),
    Push(Push),
    Pop(Pop),
    Call(Call),
    Ret,
    EnableInterrupts,
    DisableInterrupts,
    InterruptReturn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    UnknownOpcode,
    InvalidRegister,
    ReservedBits,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    ImmediateTooLarge,
}

impl EncodedInstruction {
    /// Encode a canonical 32-bit instruction word.
    pub fn encode(self) -> Result<Word, EncodeError> {
        let binary = |opcode: Word, dst: Register, src: Register| {
            opcode | (((dst as Word) & 3) << 8) | (((src as Word) & 3) << 10) | (((dst as Word) >> 2) << 12) | (((src as Word) >> 2) << 13)
        };
        Ok(match self {
            Self::Nop => 1,
            Self::Halt => 31,
            Self::MoveImmediate(i) => {
                if i.value > 0x3f_ffff {
                    return Err(EncodeError::ImmediateTooLarge);
                }
                match i.dst {
                    Register::PC => 16 | (i.value << 10),
                    Register::SP => 17 | (i.value << 10),
                    _ => 2 | ((i.dst as Word) << 8) | (i.value << 10),
                }
            }
            Self::Move(i) => binary(3, i.dst, i.src),
            Self::Add(i) => binary(4, i.dst, i.src),
            Self::Subtract(i) => binary(5, i.dst, i.src),
            Self::Multiply(i) => binary(22, i.dst, i.src),
            Self::Divide(i) => binary(23, i.dst, i.src),
            Self::ShiftLeft(i) => binary(24, i.dst, i.src),
            Self::ShiftRight(i) => binary(25, i.dst, i.src),
            Self::RotateLeft(i) => binary(26, i.dst, i.src),
            Self::RotateRight(i) => binary(27, i.dst, i.src),
            Self::Load(i) => binary(6, i.dst, i.src),
            Self::Store(i) => binary(7, i.dst, i.src),
            Self::Compare(i) => binary(8, i.dst, i.src),
            Self::And(i) => binary(12, i.dst, i.src),
            Self::Or(i) => binary(13, i.dst, i.src),
            Self::Xor(i) => binary(14, i.dst, i.src),
            Self::Push(i) => 18 | ((i.reg as Word) << 8),
            Self::Pop(i) => 19 | ((i.reg as Word) << 8),
            Self::Call(i) => {
                if i.target >= crate::MEMORY_WORDS as Word { return Err(EncodeError::ImmediateTooLarge); }
                20 | (i.target << 8)
            },
            Self::Ret => 21,
            Self::EnableInterrupts => 28,
            Self::DisableInterrupts => 29,
            Self::InterruptReturn => 30,
            Self::Jump(i) => {
                if i.target >= crate::MEMORY_WORDS as Word { return Err(EncodeError::ImmediateTooLarge); }
                let opcode = match i.condition { JumpCondition::Always => 9, JumpCondition::Equal => 10, JumpCondition::NotEqual => 11, JumpCondition::Overflow => 15 };
                opcode | (i.target << 8)
            },
        })
    }
    /// Reject malformed register fields and nonzero reserved bits.
    pub fn decode(word: Word) -> Result<Self, DecodeError> {
        // The wire format stays 32 bits even if Word is widened later.
        if u64::from(word) >> 32 != 0 {
            return Err(DecodeError::ReservedBits);
        }
        let opcode = word & 0xff;
        if opcode == 1 {
            return if word == 1 {
                Ok(Self::Nop)
            } else {
                Err(DecodeError::ReservedBits)
            };
        }
        if opcode == 31 { return if word == 31 { Ok(Self::Halt) } else { Err(DecodeError::ReservedBits) }; }
        if (28..=30).contains(&opcode) {
            if word != opcode { return Err(DecodeError::ReservedBits); }
            return Ok(match opcode { 28 => Self::EnableInterrupts, 29 => Self::DisableInterrupts, _ => Self::InterruptReturn });
        }
        if opcode == 21 { return if word == 21 { Ok(Self::Ret) } else { Err(DecodeError::ReservedBits) }; }
        if opcode == 20 {
            let target = word >> 8;
            if target >= crate::MEMORY_WORDS as Word { return Err(DecodeError::ReservedBits); }
            return Ok(Self::Call(Call { target }));
        }
        if opcode == 18 || opcode == 19 {
            if word >> 11 != 0 { return Err(DecodeError::ReservedBits); }
            let reg = Register::from_bits((word >> 8) & 7)?;
            return Ok(if opcode == 18 { Self::Push(Push { reg }) } else { Self::Pop(Pop { reg }) });
        }
        if opcode == 16 || opcode == 17 {
            if word & 0x300 != 0 { return Err(DecodeError::ReservedBits); }
            let dst = if opcode == 16 { Register::PC } else { Register::SP };
            return Ok(Self::MoveImmediate(MoveImmediate { dst, value: word >> 10 }));
        }
        if (9..=11).contains(&opcode) || opcode == 15 {
            let target = word >> 8;
            if target >= crate::MEMORY_WORDS as Word { return Err(DecodeError::ReservedBits); }
            let condition = match opcode { 9 => JumpCondition::Always, 10 => JumpCondition::Equal, 11 => JumpCondition::NotEqual, 15 => JumpCondition::Overflow, _ => unreachable!() };
            return Ok(Self::Jump(Jump { target, condition }));
        }
        if !(2..=8).contains(&opcode) && !(12..=14).contains(&opcode) && !(22..=27).contains(&opcode) {
            return Err(DecodeError::UnknownOpcode);
        }
        if opcode != 2 && word >> 14 != 0 {
            return Err(DecodeError::ReservedBits);
        }
        let dst = Register::from_bits(((word >> 8) & 3) | if opcode == 2 { 0 } else { ((word >> 12) & 1) << 2 })?;
        if opcode == 2 {
            return Ok(Self::MoveImmediate(MoveImmediate {
                dst,
                value: word >> 10,
            }));
        }
        let src = Register::from_bits(((word >> 10) & 3) | (((word >> 13) & 1) << 2))?;
        Ok(match opcode {
            3 => Self::Move(Move { dst, src }),
            4 => Self::Add(Add { dst, src }),
            5 => Self::Subtract(Subtract { dst, src }),
            6 => Self::Load(Load { dst, src }),
            7 => Self::Store(Store { dst, src }),
            8 => Self::Compare(Compare { dst, src }),
            12 => Self::And(And { dst, src }),
            13 => Self::Or(Or { dst, src }),
            14 => Self::Xor(Xor { dst, src }),
            22 => Self::Multiply(Multiply { dst, src }),
            23 => Self::Divide(Divide { dst, src }),
            24 => Self::ShiftLeft(ShiftLeft { dst, src }),
            25 => Self::ShiftRight(ShiftRight { dst, src }),
            26 => Self::RotateLeft(RotateLeft { dst, src }),
            27 => Self::RotateRight(RotateRight { dst, src }),
            _ => unreachable!(),
        })
    }
}
impl Instruction for EncodedInstruction {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        if cpu.halted { return Ok(cpu.clone()); }
        match self {
            Self::Nop => Nop.execute(cpu),
            Self::Halt => {
                let mut next = cpu.clone();
                next.halted = true;
                Ok(next)
            }
            Self::MoveImmediate(i) => i.execute(cpu),
            Self::Move(i) => i.execute(cpu),
            Self::Add(i) => i.execute(cpu),
            Self::Subtract(i) => i.execute(cpu),
            Self::Multiply(i) => i.execute(cpu),
            Self::Divide(i) => i.execute(cpu),
            Self::ShiftLeft(i) => i.execute(cpu),
            Self::ShiftRight(i) => i.execute(cpu),
            Self::RotateLeft(i) => i.execute(cpu),
            Self::RotateRight(i) => i.execute(cpu),
            Self::Load(i) => i.execute(cpu),
            Self::Store(i) => i.execute(cpu),
            Self::Compare(i) => i.execute(cpu),
            Self::And(i) => i.execute(cpu),
            Self::Or(i) => i.execute(cpu),
            Self::Xor(i) => i.execute(cpu),
            Self::Jump(i) => i.execute(cpu),
            Self::Push(i) => i.execute(cpu),
            Self::Pop(i) => i.execute(cpu),
            Self::Call(i) => i.execute(cpu),
            Self::Ret => Ret.execute(cpu),
            Self::EnableInterrupts | Self::DisableInterrupts => {
                let mut next = cpu.clone();
                if *self == Self::EnableInterrupts { next.s |= INTERRUPT_FLAG; } else { next.s &= !INTERRUPT_FLAG; }
                advance(&mut next);
                Ok(next)
            }
            Self::InterruptReturn => {
                if !cpu.in_interrupt { return Err(InstructionExecutionError::NotInInterrupt); }
                check_stack(cpu, false)?;
                if cpu.sp > crate::STACK_TOP - 2 { return Err(InstructionExecutionError::StackUnderflow); }
                let flags = cpu.memory.read(cpu.sp).map_err(InstructionExecutionError::MemoryAccess)?;
                let target = cpu.memory.read(cpu.sp + 1).map_err(InstructionExecutionError::MemoryAccess)?;
                if target >= crate::MEMORY_WORDS as Word { return Err(InstructionExecutionError::InvalidReturnAddress(target)); }
                let mut next = cpu.clone();
                next.sp += 2;
                next.s = flags;
                next.pc = target;
                next.in_interrupt = false;
                Ok(next)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MEMORY_WORDS, MemoryAccessError};
    #[test]
    fn encoding_roundtrips_and_rejects_invalid_words() {
        use Register::*;
        let instructions = [
            EncodedInstruction::Nop,
            EncodedInstruction::Halt,
            EncodedInstruction::MoveImmediate(MoveImmediate {
                dst: C,
                value: 0x3f_ffff,
            }),
            EncodedInstruction::Move(Move { dst: A, src: B }),
            EncodedInstruction::Add(Add { dst: B, src: C }),
            EncodedInstruction::Subtract(Subtract { dst: C, src: A }),
            EncodedInstruction::Load(Load { dst: A, src: A }),
            EncodedInstruction::Store(Store { dst: B, src: B }),
            EncodedInstruction::Compare(Compare { dst: S, src: A }),
            EncodedInstruction::And(And { dst: A, src: B }),
            EncodedInstruction::Or(Or { dst: B, src: C }),
            EncodedInstruction::Xor(Xor { dst: C, src: S }),
            EncodedInstruction::Jump(Jump { target: 32767, condition: JumpCondition::Always }),
            EncodedInstruction::Jump(Jump { target: 5, condition: JumpCondition::Equal }),
            EncodedInstruction::Jump(Jump { target: 0, condition: JumpCondition::NotEqual }),
            EncodedInstruction::Jump(Jump { target: 17, condition: JumpCondition::Overflow }),
        ];
        for instruction in instructions {
            assert_eq!(
                EncodedInstruction::decode(instruction.encode().unwrap()),
                Ok(instruction)
            );
        }
        assert_eq!(EncodedInstruction::decode(1), Ok(EncodedInstruction::Nop));
        assert_eq!(
            EncodedInstruction::decode(0),
            Err(DecodeError::UnknownOpcode)
        );
        assert_eq!(
            EncodedInstruction::decode(0x101),
            Err(DecodeError::ReservedBits)
        );
        assert_eq!(EncodedInstruction::decode(31 | (1 << 8)), Err(DecodeError::ReservedBits));
        assert_eq!(EncodedInstruction::decode(9 | (32768 << 8)), Err(DecodeError::ReservedBits));
        assert_eq!(
            EncodedInstruction::decode(3 | (1 << 14)),
            Err(DecodeError::ReservedBits)
        );
        assert_eq!(
            EncodedInstruction::MoveImmediate(MoveImmediate {
                dst: A,
                value: 0x40_0000
            })
            .encode(),
            Err(EncodeError::ImmediateTooLarge)
        );
    }
    #[test]
    fn bitwise_ops_use_input_registers_and_advance() {
        use Register::*;
        let cpu = Cpu { a: 0b1010, b: 0b1100, s: 0x80, pc: 9, ..Cpu::default() };
        assert_eq!((And { dst: A, src: B }.execute(&cpu).unwrap().a, Or { dst: A, src: B }.execute(&cpu).unwrap().a, Xor { dst: A, src: B }.execute(&cpu).unwrap().a), (8, 14, 6));
        let result = Xor { dst: S, src: S }.execute(&cpu).unwrap();
        assert_eq!((result.s, result.pc, cpu.s), (0, 10, 0x80));
    }
    #[test]
    fn comparison_and_jumps_preserve_other_flags_and_input() {
        use Register::*;
        let cpu = Cpu { s: 0x10, a: 4, b: 4, pc: 3, ..Cpu::default() };
        let equal = Compare { dst: A, src: B }.execute(&cpu).unwrap();
        assert_eq!((cpu.s, cpu.pc), (0x10, 3));
        assert_eq!((equal.s, equal.pc), (0x11, 4));
        let cmp_s = Compare { dst: S, src: A }.execute(&equal).unwrap();
        assert_eq!((cmp_s.s, cmp_s.pc), (0x10, 5));
        for (condition, state, expected) in [(JumpCondition::Always, &cpu, 99), (JumpCondition::Equal, &equal, 99), (JumpCondition::Equal, &cpu, 4), (JumpCondition::NotEqual, &cpu, 99), (JumpCondition::NotEqual, &equal, 5)] {
            assert_eq!(Jump { target: 99, condition }.execute(state).unwrap().pc, expected);
        }
        assert!(Jump { target: MEMORY_WORDS as Word, condition: JumpCondition::Always }.execute(&cpu).is_err());
        assert_eq!(Jump { target: MEMORY_WORDS as Word, condition: JumpCondition::Equal }.execute(&cpu).unwrap().pc, 4);
    }
    #[test]
    fn arithmetic_faults_set_flag_without_wrapping_and_can_resume_at_jo() {
        use Register::*;
        let cpu = Cpu { a: Word::MAX, b: 1, s: EQUAL_FLAG | 0x80, pc: 9, ..Cpu::default() };
        let Err(InstructionExecutionError::ArithmeticOverflow(fault)) = (Add { dst: A, src: B }).execute(&cpu) else { panic!("expected overflow"); };
        assert_eq!((fault.a, fault.b, fault.s, fault.pc), (Word::MAX, 1, 0x83, 10));
        assert_eq!((cpu.a, cpu.s, cpu.pc), (Word::MAX, 0x81, 9));
        assert_eq!(Jump { target: 42, condition: JumpCondition::Overflow }.execute(&fault).unwrap().pc, 42);
        assert_eq!(Jump { target: 42, condition: JumpCondition::Overflow }.execute(&cpu).unwrap().pc, 10);
        let clear = Subtract { dst: A, src: B }.execute(&fault).unwrap();
        assert_eq!((clear.a, clear.s, clear.pc), (Word::MAX - 1, 0x81, 11));
        let underflow = Cpu { a: 0, b: 1, s: 0x81, pc: 5, ..Cpu::default() };
        let Err(InstructionExecutionError::ArithmeticOverflow(fault)) = (Subtract { dst: A, src: B }).execute(&underflow) else { panic!("expected underflow"); };
        assert_eq!((fault.a, fault.s, fault.pc), (0, 0x83, 6));
        let s_dst = Cpu { s: 1, a: 1, ..Cpu::default() };
        assert_eq!(Add { dst: S, src: A }.execute(&s_dst).unwrap().s, 0);
        let s_fault = Cpu { s: Word::MAX, a: 1, ..Cpu::default() };
        let Err(InstructionExecutionError::ArithmeticOverflow(fault)) = (Add { dst: S, src: A }).execute(&s_fault) else { panic!("expected overflow"); };
        assert_eq!(fault.s, Word::MAX);
        let cmp = Compare { dst: A, src: B }.execute(&fault).unwrap();
        assert_ne!(cmp.s & OVERFLOW_FLAG, 0);
    }
    #[test]
    fn encoded_program_runs_from_unified_memory() {
        use Register::*;
        let program = [
            EncodedInstruction::MoveImmediate(MoveImmediate { dst: A, value: 100 }),
            EncodedInstruction::MoveImmediate(MoveImmediate { dst: B, value: 41 }),
            EncodedInstruction::MoveImmediate(MoveImmediate { dst: C, value: 1 }),
            EncodedInstruction::Add(Add { dst: B, src: C }),
            EncodedInstruction::Store(Store { dst: A, src: B }),
            EncodedInstruction::Load(Load { dst: C, src: A }),
        ];
        let mut cpu = Cpu::default();
        for (address, instruction) in program.into_iter().enumerate() {
            cpu.memory
                .write(address as Word, instruction.encode().unwrap())
                .unwrap();
        }
        for _ in program {
            let instruction = EncodedInstruction::decode(cpu.memory.read(cpu.pc).unwrap()).unwrap();
            cpu = instruction.execute(&cpu).unwrap();
        }
        assert_eq!((cpu.pc, cpu.a, cpu.b, cpu.c), (6, 100, 42, 42));
        assert_eq!(cpu.memory.read(100), Ok(42));
    }
    #[test]
    fn load_store_share_memory_until_write_and_fail_without_mutating_input() {
        use Register::*;
        let cpu = Cpu {
            a: 1024,
            b: 123,
            ..Cpu::default()
        };
        let next = Store { dst: A, src: B }.execute(&cpu).unwrap();
        assert_eq!(cpu.memory.read(1024), Ok(0));
        assert_eq!(next.memory.read(1024), Ok(123));
        assert_eq!(Load { dst: A, src: A }.execute(&next).unwrap().a, 123);
        let invalid = Cpu {
            a: MEMORY_WORDS as Word,
            ..cpu
        };
        let error = InstructionExecutionError::MemoryAccess(MemoryAccessError {
            address: MEMORY_WORDS as Word,
        });
        assert_eq!(Store { dst: A, src: B }.execute(&invalid), Err(error.clone()));
        assert_eq!(Load { dst: B, src: A }.execute(&invalid), Err(error));
        assert_eq!(invalid.pc, 0);
    }
}
