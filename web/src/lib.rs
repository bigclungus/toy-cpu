//! WebAssembly execution session around the CPU library.
use std::cell::RefCell;
use toy_cpu::{Device, Add, And, Or, Xor, Compare, Cpu, Divide, EncodedInstruction, Instruction, InstructionExecutionError, Jump, JumpCondition, Load, Move, MoveImmediate, Multiply, Register, RotateLeft, RotateRight, ShiftLeft, ShiftRight, Store, Subtract, Push, Pop, Call, Word, MEMORY_WORDS, STACK_BOTTOM};

#[derive(Default)]
struct Session {
    cpu: Cpu,
    length: usize,
    input_staging: Option<u8>,
}

impl Session {
    fn append(&mut self, word: Word) -> bool {
        if self.length >= MEMORY_WORDS || (self.cpu.stack_enabled() && self.length >= STACK_BOTTOM as usize) { return false; }
        self.cpu.memory.write(self.length as Word, word).unwrap();
        self.length += 1;
        true
    }

    // 0 = finished, 1 = executed, 2 = invalid encoding, 3 = memory error, 4 = arithmetic fault, 12 = halted.
    fn step(&mut self) -> u32 {
        if self.cpu.halted { return 12; }
        if self.cpu.pc as usize >= self.length { return 0; }
        match self.cpu.service_interrupt() {
            Ok(true) => return 1,
            Ok(false) => {},
            Err(error) => return error_code(error),
        }
        let mut candidate = self.cpu.clone();
        let Ok(word) = candidate.memory.read_consuming(candidate.pc) else { return 3; };
        let Ok(instruction) = EncodedInstruction::decode(word) else { return 2; };
        match instruction.execute(&candidate) {
            Ok(next) => { self.cpu = next; if self.cpu.halted { 12 } else { 1 } }
            Err(InstructionExecutionError::ArithmeticOverflow(mut state)) => { state.memory = self.cpu.memory.clone(); self.cpu = *state; 4 }
            Err(error) => error_code(error),
        }
    }
}

fn error_code(error: InstructionExecutionError) -> u32 {
    match error {
        InstructionExecutionError::MemoryAccess(_) => 3,
        InstructionExecutionError::StackDisabled => 5,
        InstructionExecutionError::StackOverflow => 6,
        InstructionExecutionError::StackUnderflow => 7,
        InstructionExecutionError::InvalidStackPointer(_) => 8,
        InstructionExecutionError::InvalidReturnAddress(_) => 9,
        InstructionExecutionError::DivisionByZero => 10,
        InstructionExecutionError::NotInInterrupt => 11,
        InstructionExecutionError::ArithmeticOverflow(_) => 4,
    }
}

fn register(value: u32) -> Option<Register> {
    match value { 0 => Some(Register::A), 1 => Some(Register::B), 2 => Some(Register::C), 3 => Some(Register::S), 4 => Some(Register::PC), 5 => Some(Register::SP), _ => None }
}

// Returns zero for invalid operands or unknown instructions; no valid encoding is zero.
fn encode_instruction(op: u32, dst: u32, operand: u32) -> Word {
    let instruction = match op {
        1 if dst == 0 && operand == 0 => EncodedInstruction::Nop,
        2 => match register(dst) { Some(dst) => EncodedInstruction::MoveImmediate(MoveImmediate { dst, value: operand }), None => return 0 },
        3..=8 | 12..=14 | 22..=27 => {
            let (Some(dst), Some(src)) = (register(dst), register(operand)) else { return 0; };
            match op {
                3 => EncodedInstruction::Move(Move { dst, src }),
                4 => EncodedInstruction::Add(Add { dst, src }),
                5 => EncodedInstruction::Subtract(Subtract { dst, src }),
                6 => EncodedInstruction::Load(Load { dst, src }),
                7 => EncodedInstruction::Store(Store { dst, src }),
                8 => EncodedInstruction::Compare(Compare { dst, src }),
                12 => EncodedInstruction::And(And { dst, src }),
                13 => EncodedInstruction::Or(Or { dst, src }),
                14 => EncodedInstruction::Xor(Xor { dst, src }),
                22 => EncodedInstruction::Multiply(Multiply { dst, src }),
                23 => EncodedInstruction::Divide(Divide { dst, src }),
                24 => EncodedInstruction::ShiftLeft(ShiftLeft { dst, src }),
                25 => EncodedInstruction::ShiftRight(ShiftRight { dst, src }),
                26 => EncodedInstruction::RotateLeft(RotateLeft { dst, src }),
                27 => EncodedInstruction::RotateRight(RotateRight { dst, src }),
                _ => unreachable!(),
            }
        }
        18 if operand == 0 => match register(dst) { Some(reg) => EncodedInstruction::Push(Push { reg }), None => return 0 },
        19 if operand == 0 => match register(dst) { Some(reg) => EncodedInstruction::Pop(Pop { reg }), None => return 0 },
        20 if dst == 0 => EncodedInstruction::Call(Call { target: operand }),
        21 if dst == 0 && operand == 0 => EncodedInstruction::Ret,
        28 if dst == 0 && operand == 0 => EncodedInstruction::EnableInterrupts,
        29 if dst == 0 && operand == 0 => EncodedInstruction::DisableInterrupts,
        30 if dst == 0 && operand == 0 => EncodedInstruction::InterruptReturn,
        31 if dst == 0 && operand == 0 => EncodedInstruction::Halt,
        9..=11 | 15 if dst == 0 => EncodedInstruction::Jump(Jump { target: operand, condition: match op { 9 => JumpCondition::Always, 10 => JumpCondition::Equal, 11 => JumpCondition::NotEqual, 15 => JumpCondition::Overflow, _ => unreachable!() } }),
        _ => return 0,
    };
    instruction.encode().unwrap_or(0)
}

thread_local! { static SESSION: RefCell<Session> = RefCell::new(Session::default()); }

// SAFETY: These export names are unique within this WebAssembly module.
#[unsafe(no_mangle)]
pub extern "C" fn encode(op: u32, dst: u32, operand: u32) -> Word { encode_instruction(op, dst, operand) }
// The inspector uses the same strict decoder as execution before displaying operands.
#[unsafe(no_mangle)]
pub extern "C" fn valid_instruction(word: Word) -> u32 { u32::from(EncodedInstruction::decode(word).is_ok()) }
#[unsafe(no_mangle)]
pub extern "C" fn reset() { SESSION.with(|s| *s.borrow_mut() = Session::default()); }
#[unsafe(no_mangle)]
pub extern "C" fn enable_stack() -> u32 {
    SESSION.with(|s| { let mut session = s.borrow_mut(); if session.length > STACK_BOTTOM as usize { return 0; } u32::from(session.cpu.enable_stack()) })
}
#[unsafe(no_mangle)]
pub extern "C" fn append(word: Word) -> u32 { SESSION.with(|s| u32::from(s.borrow_mut().append(word))) }
#[unsafe(no_mangle)]
pub extern "C" fn step() -> u32 { SESSION.with(|s| s.borrow_mut().step()) }
#[unsafe(no_mangle)]
pub extern "C" fn register_s() -> Word { SESSION.with(|s| s.borrow().cpu.s) }
#[unsafe(no_mangle)]
pub extern "C" fn register_a() -> Word { SESSION.with(|s| s.borrow().cpu.a) }
#[unsafe(no_mangle)]
pub extern "C" fn register_b() -> Word { SESSION.with(|s| s.borrow().cpu.b) }
#[unsafe(no_mangle)]
pub extern "C" fn register_c() -> Word { SESSION.with(|s| s.borrow().cpu.c) }
#[unsafe(no_mangle)]
pub extern "C" fn pc() -> Word { SESSION.with(|s| s.borrow().cpu.pc) }
#[unsafe(no_mangle)]
pub extern "C" fn register_sp() -> Word { SESSION.with(|s| s.borrow().cpu.sp) }
// The UI validates addresses before calling this; invalid addresses read as zero.
#[unsafe(no_mangle)]
pub extern "C" fn memory_read(address: Word) -> Word { SESSION.with(|s| s.borrow().cpu.memory.read(address).unwrap_or(0)) }
// Devices are added only after the complete program (including gaps) has been loaded.
#[unsafe(no_mangle)]
pub extern "C" fn device_add(address: Word, kind: u32) -> u32 {
    let device = match kind { 1 => Device::Lamp(false), 2 => Device::Switch(false), 3 => Device::TextOut, 4 => Device::TextIn, _ => return 0 };
    SESSION.with(|s| u32::from(s.borrow_mut().cpu.memory.map_device(address, device)))
}
#[unsafe(no_mangle)]
pub extern "C" fn device_handler(address: Word, handler: Word) -> u32 {
    SESSION.with(|s| u32::from(s.borrow_mut().cpu.memory.set_interrupt_handler(address, handler)))
}
#[unsafe(no_mangle)]
pub extern "C" fn device_set_switch(address: Word, value: u32) -> u32 {
    SESSION.with(|s| u32::from(s.borrow_mut().cpu.memory.set_switch(address, value != 0)))
}
// 0/1 = state, 2 = not a device.
#[unsafe(no_mangle)]
pub extern "C" fn device_state(address: Word) -> u32 {
    SESSION.with(|s| match s.borrow().cpu.memory.device(address) {
        Some(Device::Lamp(value) | Device::Switch(value)) => u32::from(value),
        _ => 2,
    })
}

// Stage exactly one character for the device submission.
#[unsafe(no_mangle)]
pub extern "C" fn text_stage_clear() { SESSION.with(|s| s.borrow_mut().input_staging = None); }
#[unsafe(no_mangle)]
pub extern "C" fn text_stage_push(byte: u32) -> u32 {
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        if !(byte == 10 || (32..=126).contains(&byte)) || s.input_staging.is_some() { return 0; }
        s.input_staging = Some(byte as u8);
        1
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn text_submit(address: Word) -> u32 {
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        let character = s.input_staging.take();
        u32::from(character.is_some_and(|c| s.cpu.memory.submit_text(address, &[c])))
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn text_length(address: Word) -> u32 {
    SESSION.with(|s| u32::from(s.borrow().cpu.memory.text_cell(address).is_some()))
}
#[unsafe(no_mangle)]
pub extern "C" fn text_byte(address: Word, index: u32) -> u32 {
    SESSION.with(|s| if index == 0 { s.borrow().cpu.memory.text_cell(address).unwrap_or(0) as u32 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn devices_route_reads_writes_faults_and_reset() {
        let mut s = Session::default();
        // movi a, 100; movi b, 7; store a,b; movi a, 101; load c,a
        for (op, dst, arg) in [(2,0,100), (2,1,7), (7,0,1), (2,0,101), (6,2,0)] {
            assert!(s.append(encode_instruction(op, dst, arg)));
        }
        assert!(s.cpu.memory.map_device(100, Device::Lamp(false)));
        assert!(s.cpu.memory.map_device(101, Device::Switch(false)));
        assert!(!s.cpu.memory.map_device(100, Device::Switch(false)));
        assert!(!s.cpu.memory.map_device(MEMORY_WORDS as u32, Device::Lamp(false)));
        assert!(s.cpu.memory.set_switch(101, true));
        for _ in 0..5 { assert_eq!(s.step(), 1); }
        assert_eq!(s.cpu.memory.device(100), Some(Device::Lamp(true)));
        assert_eq!((s.cpu.c, s.cpu.pc), (1, 5));
        assert_eq!(s.cpu.memory.read(100), Err(toy_cpu::MemoryAccessError { address: 100 }));
        assert!(s.cpu.memory.write(100, 0).is_ok());
        assert_eq!(s.cpu.memory.device(100), Some(Device::Lamp(false)));
        s.cpu.pc = 4;
        s.cpu.a = 100;
        let before = s.cpu.clone();
        assert_eq!(s.step(), 3);
        assert_eq!(s.cpu, before);
        s.cpu.pc = 2;
        s.cpu.a = 101;
        let before = s.cpu.clone();
        assert_eq!(s.step(), 3);
        assert_eq!(s.cpu, before);
        assert!(!s.cpu.memory.set_switch(100, true));
        s = Session::default();
        assert!(s.cpu.memory.map_device(100, Device::Lamp(false)));
        assert!(s.cpu.memory.map_device(101, Device::Switch(false)));
        assert_eq!(s.cpu.memory.device(100), Some(Device::Lamp(false)));
        assert_eq!(s.cpu.memory.device(101), Some(Device::Switch(false)));
    }

    #[test]
    fn instruction_fetch_obeys_device_read_rules() {
        let mut s = Session::default();
        assert!(s.append(encode_instruction(9, 0, 1)));
        assert!(s.append(0)); // A loader-created gap inside the loaded image.
        assert!(s.append(encode_instruction(1, 0, 0)));
        assert!(s.cpu.memory.map_device(1, Device::Lamp(false)));
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.pc, 1);
        let before = s.cpu.clone();
        assert_eq!(s.step(), 3);
        assert_eq!(s.cpu, before);
    }

    #[test]
    fn arithmetic_fault_stops_then_can_branch_on_overflow() {
        let mut s = Session::default();
        for (op, dst, arg) in [(2,0,0), (2,1,1), (5,0,1), (15,0,5), (2,2,99), (2,2,42)] {
            assert!(s.append(encode_instruction(op, dst, arg)));
        }
        assert_eq!(s.step(), 1);
        assert_eq!(s.step(), 1);
        assert_eq!(s.step(), 4);
        assert_eq!((s.cpu.a, s.cpu.s, s.cpu.pc), (0, 2, 3));
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.pc, 5);
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.c, 42);
    }
    #[test]
    fn all_instructions_execute_from_unified_memory() {
        let mut s = Session::default();
        for (op, dst, arg) in [(2,0,100), (2,1,41), (2,2,1), (4,1,2), (7,0,1), (6,2,0), (3,0,2), (5,0,1), (1,0,0)] {
            let word = encode_instruction(op, dst, arg);
            assert_ne!(word, 0);
            assert!(s.append(word));
        }
        for _ in 0..9 { assert_eq!(s.step(), 1); }
        assert_eq!((s.cpu.a, s.cpu.b, s.cpu.c, s.cpu.pc), (0, 42, 42, 9));
        assert_eq!(s.cpu.memory.read(100), Ok(42));
        assert_eq!(s.step(), 0);
    }
    #[test]
    fn rejects_invalid_encodings_and_operands_and_propagates_memory_errors() {
        assert_eq!(encode_instruction(0, 0, 0), 0);
        assert_eq!(encode_instruction(2, 0, 0x40_0000), 0);
        assert_eq!(encode_instruction(3, 6, 0), 0);
        assert_eq!(encode_instruction(3, 0, 6), 0);
        assert_eq!(encode_instruction(9, 0, MEMORY_WORDS as u32), 0);
        let mut s = Session::default();
        assert!(s.append(0));
        assert_eq!(s.step(), 2);
        s.cpu.memory.write(0, encode_instruction(6, 0, 1)).unwrap();
        s.cpu.b = MEMORY_WORDS as Word;
        assert_eq!(s.step(), 3);
        assert_eq!(s.cpu.pc, 0);
    }
    #[test]
    fn bitwise_instructions_encode_and_execute() {
        let mut s = Session::default();
        for (op, dst, arg) in [(2,0,10), (2,1,12), (12,0,1), (13,0,1), (14,0,1)] {
            let word = encode_instruction(op, dst, arg);
            assert_ne!(word, 0);
            assert_eq!(valid_instruction(word), 1);
            assert!(s.append(word));
        }
        for _ in 0..5 { assert_eq!(s.step(), 1); }
        assert_eq!((s.cpu.a, s.cpu.b, s.cpu.pc), (0, 12, 5));
    }
    #[test]
    fn inspector_uses_execution_decoder() {
        for (op, dst, arg) in [(1,0,0), (2,2,0x3fffff), (3,0,1), (4,1,2), (5,2,0), (6,0,2), (7,1,0), (8,3,0), (9,0,32767), (10,0,3), (11,0,0)] {
            assert_eq!(valid_instruction(encode_instruction(op, dst, arg)), 1);
        }
        for word in [0, 0x101, 3 | (1 << 14), 9 | (32768 << 8)] {
            assert_eq!(valid_instruction(word), 0);
        }
    }
    #[test]
    fn branch_program_uses_status_register() {
        let mut s = Session::default();
        for (op, dst, arg) in [(2,0,7), (2,1,7), (8,0,1), (10,0,5), (2,2,99), (11,0,7), (9,0,8), (2,2,88), (3,2,3)] {
            assert!(s.append(encode_instruction(op, dst, arg)));
        }
        for _ in 0..7 { assert_eq!(s.step(), 1); }
        assert_eq!((s.cpu.s, s.cpu.c, s.cpu.pc), (1, 1, 9));
    }
    #[test]
    fn modified_instructions_are_decoded_at_execution_time_and_capacity_is_bounded() {
        let mut s = Session::default();
        assert!(s.append(encode_instruction(1, 0, 0)));
        s.cpu.memory.write(0, encode_instruction(2, 1, 123)).unwrap();
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.b, 123);
        while s.length < MEMORY_WORDS { assert!(s.append(1)); }
        assert!(!s.append(1));
    }
}
