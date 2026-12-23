use std::sync::Arc;
use std::collections::BTreeMap;

mod instructions;
pub use instructions::*;

pub type Word = u32;

pub const CHUNK_COUNT: usize = 32;
pub const WORDS_PER_CHUNK: usize = 1024;
pub const MEMORY_WORDS: usize = CHUNK_COUNT * WORDS_PER_CHUNK;
pub const STACK_BOTTOM: Word = (MEMORY_WORDS - WORDS_PER_CHUNK) as Word;
pub const STACK_TOP: Word = MEMORY_WORDS as Word;

type Chunk = [Word; WORDS_PER_CHUNK];

/// One unified, word-addressed memory for both program and data.
/// Clones share chunks until a write needs to copy one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    chunks: [Option<Arc<Chunk>>; CHUNK_COUNT],
    devices: BTreeMap<Word, Device>,
    text: BTreeMap<Word, Option<u8>>,
    stack_enabled: bool,
    interrupt_handlers: BTreeMap<Word, Word>,
    pending_switches: std::collections::BTreeSet<Word>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device { Lamp(bool), Switch(bool), TextIn, TextOut }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryAccessError {
    pub address: Word,
}

impl Memory {
    fn location(address: Word) -> Result<(usize, usize), MemoryAccessError> {
        let index = usize::try_from(address).map_err(|_| MemoryAccessError { address })?;
        if index >= MEMORY_WORDS {
            return Err(MemoryAccessError { address });
        }
        Ok((index / WORDS_PER_CHUNK, index % WORDS_PER_CHUNK))
    }

    /// Map a new zero-initialized device. Loading code must check collisions first.
    pub fn map_device(&mut self, address: Word, device: Device) -> bool {
        if Self::location(address).is_err() || self.devices.contains_key(&address) || (self.stack_enabled && address >= STACK_BOTTOM) { return false; }
        if matches!(device, Device::TextIn | Device::TextOut) {
            self.text.insert(address, None);
        }
        self.devices.insert(address, device);
        true
    }

    pub fn device(&self, address: Word) -> Option<Device> { self.devices.get(&address).copied() }

    pub fn set_switch(&mut self, address: Word, value: bool) -> bool {
        if let Some(Device::Switch(state)) = self.devices.get_mut(&address) {
            if *state != value && self.interrupt_handlers.contains_key(&address) { self.pending_switches.insert(address); }
            *state = value; true
        } else { false }
    }

    pub fn set_interrupt_handler(&mut self, address: Word, handler: Word) -> bool {
        if !self.stack_enabled || handler >= MEMORY_WORDS as Word || !matches!(self.device(address), Some(Device::Switch(_) | Device::TextIn)) { return false; }
        self.interrupt_handlers.insert(address, handler); true
    }

    fn pending_interrupt(&self) -> Option<(Word, Word)> {
        self.interrupt_handlers.iter().find_map(|(&address, &handler)| {
            let pending = match self.device(address) {
                Some(Device::Switch(_)) => self.pending_switches.contains(&address),
                Some(Device::TextIn) => self.text[&address].is_some(),
                _ => false,
            };
            pending.then_some((address, handler))
        })
    }

    /// Accept one printable character or newline; drop new input while occupied.
    pub fn submit_text(&mut self, address: Word, line: &[u8]) -> bool {
        if self.device(address) != Some(Device::TextIn) || line.len() != 1 || !(line[0] == 10 || (32..=126).contains(&line[0])) { return false; }
        let cell = self.text.get_mut(&address).unwrap();
        if cell.is_some() { return false; }
        *cell = Some(line[0]);
        true
    }

    /// Inspect a text device's cell without consuming it.
    pub fn text_cell(&self, address: Word) -> Option<u8> {
        self.text.get(&address).copied().flatten()
    }

    /// Inspect memory without consuming input.
    pub fn read(&self, address: Word) -> Result<Word, MemoryAccessError> {
        let (chunk, offset) = Self::location(address)?;
        match self.devices.get(&address) {
            Some(Device::Lamp(_) | Device::TextOut) => return Err(MemoryAccessError { address }),
            Some(Device::Switch(value)) => return Ok(Word::from(*value)),
            Some(Device::TextIn) => return Ok(self.text[&address].unwrap_or(0) as Word),
            None => {}
        }
        Ok(self.chunks[chunk].as_ref().map_or(0, |words| words[offset]))
    }

    /// Read as an instruction, consuming text input in this memory state only.
    pub fn read_consuming(&mut self, address: Word) -> Result<Word, MemoryAccessError> {
        let value = self.read(address)?;
        if value != 0 && self.device(address) == Some(Device::TextIn) {
            *self.text.get_mut(&address).unwrap() = None;
        }
        Ok(value)
    }

    pub fn write(&mut self, address: Word, value: Word) -> Result<(), MemoryAccessError> {
        let (chunk, offset) = Self::location(address)?;
        match self.devices.get_mut(&address) {
            Some(Device::Lamp(state)) => { *state = value != 0; return Ok(()); }
            Some(Device::Switch(_) | Device::TextIn) => return Err(MemoryAccessError { address }),
            Some(Device::TextOut) => {
                if value != 0 && !(32..=126).contains(&value) { return Err(MemoryAccessError { address }); }
                *self.text.get_mut(&address).unwrap() = if value == 0 { None } else { Some(value as u8) };
                return Ok(());
            }
            None => {}
        }
        if value == 0 && self.chunks[chunk].is_none() {
            return Ok(());
        }
        let words = self.chunks[chunk].get_or_insert_with(|| Arc::new([0; WORDS_PER_CHUNK]));
        Arc::make_mut(words)[offset] = value;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cpu {
    pub s: Word,
    pub a: Word,
    pub b: Word,
    pub c: Word,
    pub pc: Word,
    pub sp: Word,
    pub memory: Memory,
    pub in_interrupt: bool,
    /// HALT stops execution until the CPU is reset or replaced.
    pub halted: bool,
}

impl Cpu {
    /// Enable an empty stack only if no devices occupy its reserved addresses.
    pub fn enable_stack(&mut self) -> bool {
        if self.memory.stack_enabled || self.memory.devices.range(STACK_BOTTOM..).next().is_some() { return false; }
        self.memory.stack_enabled = true;
        self.sp = STACK_TOP;
        true
    }

    pub fn stack_enabled(&self) -> bool { self.memory.stack_enabled }

    /// Enter one pending interrupt atomically, before fetching the next instruction.
    pub fn service_interrupt(&mut self) -> Result<bool, InstructionExecutionError> {
        if self.halted || self.in_interrupt || self.s & INTERRUPT_FLAG == 0 { return Ok(false); }
        let Some((address, handler)) = self.memory.pending_interrupt() else { return Ok(false); };
        if !self.stack_enabled() { return Err(InstructionExecutionError::StackDisabled); }
        if !(STACK_BOTTOM..=STACK_TOP).contains(&self.sp) { return Err(InstructionExecutionError::InvalidStackPointer(self.sp)); }
        if self.sp < STACK_BOTTOM + 2 { return Err(InstructionExecutionError::StackOverflow); }
        let mut next = self.clone();
        next.memory.write(next.sp - 1, self.pc).map_err(InstructionExecutionError::MemoryAccess)?;
        next.memory.write(next.sp - 2, self.s).map_err(InstructionExecutionError::MemoryAccess)?;
        next.sp -= 2;
        next.s &= !INTERRUPT_FLAG;
        next.pc = handler;
        next.in_interrupt = true;
        next.memory.pending_switches.remove(&address);
        *self = next;
        Ok(true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstructionExecutionError {
    MemoryAccess(MemoryAccessError),
    StackDisabled,
    StackOverflow,
    StackUnderflow,
    InvalidStackPointer(Word),
    InvalidReturnAddress(Word),
    NotInInterrupt,
    /// Division by zero leaves the CPU state unchanged.
    DivisionByZero,
    /// The operation did not write its destination. The supplied state has the
    /// overflow flag set and PC advanced, allowing a debugger to resume at JO.
    ArithmeticOverflow(Box<Cpu>),
}

pub trait Instruction {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError>;
}

/// Advance the instruction pointer by one word, wrapping at the word limit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nop;

impl Instruction for Nop {
    fn execute(&self, cpu: &Cpu) -> Result<Cpu, InstructionExecutionError> {
        let mut next = cpu.clone();
        next.pc = next.pc.wrapping_add(1);
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_lazy_and_zero_filled() {
        let mut memory = Memory::default();
        assert!(memory.chunks.iter().all(Option::is_none));
        assert_eq!(memory.read(0), Ok(0));
        assert_eq!(memory.read((MEMORY_WORDS - 1) as Word), Ok(0));
        memory.write(12, 0).unwrap();
        assert!(memory.chunks.iter().all(Option::is_none));
        memory.write(12, 7).unwrap();
        assert_eq!(memory.chunks.iter().filter(|c| c.is_some()).count(), 1);
        assert_eq!(memory.read(12), Ok(7));
        assert_eq!(memory.read(13), Ok(0));
    }

    #[test]
    fn chunk_boundaries_and_out_of_bounds() {
        let mut memory = Memory::default();
        for (address, value) in [(1023, 1), (1024, 2), ((MEMORY_WORDS - 1) as Word, 3)] {
            memory.write(address, value).unwrap();
            assert_eq!(memory.read(address), Ok(value));
        }
        let error = MemoryAccessError {
            address: MEMORY_WORDS as Word,
        };
        assert_eq!(memory.read(error.address), Err(error));
        assert_eq!(memory.write(error.address, 1), Err(error));
        assert!(memory.read(Word::MAX).is_err());
    }

    #[test]
    fn cloning_and_writing_copies_only_the_changed_chunk() {
        let mut original = Memory::default();
        original.write(0, 11).unwrap();
        original.write(1024, 22).unwrap();
        let mut copy = original.clone();
        assert!(Arc::ptr_eq(
            original.chunks[0].as_ref().unwrap(),
            copy.chunks[0].as_ref().unwrap()
        ));
        assert!(Arc::ptr_eq(
            original.chunks[1].as_ref().unwrap(),
            copy.chunks[1].as_ref().unwrap()
        ));
        copy.write(0, 33).unwrap();
        assert_eq!(original.read(0), Ok(11));
        assert_eq!(copy.read(0), Ok(33));
        assert!(!Arc::ptr_eq(
            original.chunks[0].as_ref().unwrap(),
            copy.chunks[0].as_ref().unwrap()
        ));
        assert!(Arc::ptr_eq(
            original.chunks[1].as_ref().unwrap(),
            copy.chunks[1].as_ref().unwrap()
        ));
    }

    #[test]
    fn nop_returns_a_new_cpu_and_advances_pc() {
        let mut cpu = Cpu {
            a: 1,
            b: 2,
            c: 3,
            pc: 9,
            ..Cpu::default()
        };
        cpu.memory.write(0, 42).unwrap();
        let next = Nop.execute(&cpu).unwrap();
        assert_eq!(cpu.pc, 9);
        assert_eq!(next.pc, 10);
        assert_eq!((next.a, next.b, next.c), (1, 2, 3));
        assert_eq!(next.memory.read(0), Ok(42));
        assert!(Arc::ptr_eq(
            cpu.memory.chunks[0].as_ref().unwrap(),
            next.memory.chunks[0].as_ref().unwrap()
        ));
        cpu.pc = Word::MAX;
        assert_eq!(Nop.execute(&cpu).unwrap().pc, 0);
    }
}
