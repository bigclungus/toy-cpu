use toy_cpu::{Cpu, Device, EncodedInstruction as I, Instruction, InstructionExecutionError as E, INTERRUPT_FLAG, STACK_BOTTOM, STACK_TOP};

fn cpu() -> Cpu {
    let mut c = Cpu::default();
    assert!(c.enable_stack());
    assert!(c.memory.map_device(100, Device::Switch(false)));
    assert!(c.memory.map_device(200, Device::TextIn));
    assert!(c.memory.set_interrupt_handler(100, 12));
    assert!(c.memory.set_interrupt_handler(200, 20));
    c.pc = 3; c.s = 0x81;
    c
}

#[test]
fn interrupt_priority_saves_restores_and_blocks_nested_entry() {
    let mut c = cpu();
    assert!(c.memory.set_switch(100, true));
    assert!(c.memory.submit_text(200, b"A"));
    assert!(!c.service_interrupt().unwrap());
    c = I::EnableInterrupts.execute(&c).unwrap();
    assert_eq!((c.pc, c.s), (4, 0x81 | INTERRUPT_FLAG));
    assert!(c.service_interrupt().unwrap());
    assert_eq!((c.pc, c.sp, c.s), (12, STACK_TOP - 2, 0x81));
    assert_eq!(c.memory.read(STACK_TOP - 1), Ok(4));
    assert_eq!(c.memory.read(STACK_TOP - 2), Ok(0x81 | INTERRUPT_FLAG));
    c = I::EnableInterrupts.execute(&c).unwrap();
    assert!(!c.service_interrupt().unwrap());
    c = I::InterruptReturn.execute(&c).unwrap();
    assert_eq!((c.pc, c.sp, c.s), (4, STACK_TOP, 0x81 | INTERRUPT_FLAG));
    assert!(c.service_interrupt().unwrap());
    assert_eq!(c.pc, 20);
    c = I::InterruptReturn.execute(&c).unwrap();
    assert!(c.service_interrupt().unwrap(), "unread input remains pending");
    assert_eq!(c.memory.read_consuming(200), Ok(65));
    c = I::InterruptReturn.execute(&c).unwrap();
    assert!(!c.service_interrupt().unwrap());
    c = I::DisableInterrupts.execute(&c).unwrap();
    assert_eq!(c.s & INTERRUPT_FLAG, 0);
}

#[test]
fn switch_coalesces_and_failed_entry_or_return_is_atomic() {
    let mut c = cpu(); c.s |= INTERRUPT_FLAG;
    assert!(c.memory.set_switch(100, true));
    assert!(c.memory.set_switch(100, false));
    c.sp = STACK_BOTTOM + 1;
    let before = c.clone();
    assert_eq!(c.service_interrupt(), Err(E::StackOverflow));
    assert_eq!(c, before);
    c.sp = STACK_TOP;
    assert!(c.service_interrupt().unwrap());
    let mut broken = c.clone();
    broken.memory.write(STACK_TOP - 1, STACK_TOP).unwrap();
    let before = broken.clone();
    assert_eq!(I::InterruptReturn.execute(&broken), Err(E::InvalidReturnAddress(STACK_TOP)));
    assert_eq!(broken, before);
    c = I::InterruptReturn.execute(&c).unwrap();
    assert!(!c.service_interrupt().unwrap());
    let before = c.clone();
    assert_eq!(I::InterruptReturn.execute(&c), Err(E::NotInInterrupt));
    assert_eq!(c, before);
}

#[test]
fn encodings_and_invalid_device_handlers() {
    for instruction in [I::EnableInterrupts, I::DisableInterrupts, I::InterruptReturn] {
        let word = instruction.encode().unwrap();
        assert_eq!(I::decode(word), Ok(instruction));
        assert!(I::decode(word | 0x100).is_err());
    }
    let mut c = Cpu::default();
    assert!(c.memory.map_device(10, Device::Switch(false)));
    assert!(!c.memory.set_interrupt_handler(10, 1));
    assert!(c.enable_stack());
    assert!(!c.memory.set_interrupt_handler(10, STACK_TOP));
    assert!(!c.memory.set_interrupt_handler(11, 1));
}
