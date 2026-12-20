//! Browser adapter: a tiny program format and execution session around the CPU library.
use std::cell::RefCell;
use toy_cpu::{Cpu, Instruction, Nop, Word, MEMORY_WORDS};

const NOP: Word = 1;

#[derive(Default)]
struct Session {
    cpu: Cpu,
    length: usize,
}

impl Session {
    fn append(&mut self, opcode: Word) -> bool {
        if self.length >= MEMORY_WORDS || opcode != NOP {
            return false;
        }
        self.cpu.memory.write(self.length as Word, opcode).unwrap();
        self.length += 1;
        true
    }

    // 0 = program finished, 1 = instruction executed, 2 = invalid memory/opcode.
    fn step(&mut self) -> u32 {
        let pc = self.cpu.pc as usize;
        if pc >= self.length {
            return 0;
        }
        match self.cpu.memory.read(self.cpu.pc) {
            Ok(NOP) => {
                self.cpu = Nop.execute(&self.cpu).unwrap();
                1
            }
            _ => 2,
        }
    }
}

thread_local! { static SESSION: RefCell<Session> = RefCell::new(Session::default()); }

#[no_mangle]
pub extern "C" fn reset() { SESSION.with(|s| *s.borrow_mut() = Session::default()); }
#[no_mangle]
pub extern "C" fn append(opcode: Word) -> u32 {
    SESSION.with(|s| u32::from(s.borrow_mut().append(opcode)))
}
#[no_mangle]
pub extern "C" fn step() -> u32 { SESSION.with(|s| s.borrow_mut().step()) }
#[no_mangle]
pub extern "C" fn register_a() -> Word { SESSION.with(|s| s.borrow().cpu.a) }
#[no_mangle]
pub extern "C" fn register_b() -> Word { SESSION.with(|s| s.borrow().cpu.b) }
#[no_mangle]
pub extern "C" fn register_c() -> Word { SESSION.with(|s| s.borrow().cpu.c) }
#[no_mangle]
pub extern "C" fn pc() -> Word { SESSION.with(|s| s.borrow().cpu.pc) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn program_executes_the_cpu_instruction_and_stops() {
        let mut s = Session::default();
        assert!(s.append(NOP));
        assert!(s.append(NOP));
        assert_eq!(s.cpu.memory.read(0), Ok(NOP));
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.pc, 1);
        assert_eq!(s.step(), 1);
        assert_eq!(s.cpu.pc, 2);
        assert_eq!(s.step(), 0);
        assert_eq!((s.cpu.a, s.cpu.b, s.cpu.c), (0, 0, 0));
    }
    #[test]
    fn rejects_bad_opcodes_and_overlong_programs() {
        let mut s = Session::default();
        assert!(!s.append(0));
        for _ in 0..MEMORY_WORDS { assert!(s.append(NOP)); }
        assert!(!s.append(NOP));
        s.cpu.memory.write(0, 42).unwrap();
        assert_eq!(s.step(), 2);
        assert_eq!(s.cpu.pc, 0);
    }
}
