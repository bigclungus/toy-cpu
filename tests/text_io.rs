use toy_cpu::{Cpu, Device, Instruction, Load, Memory, Register, Store, TEXT_CAPACITY};

#[test]
fn input_is_atomic_bounded_and_copy_on_write() {
    let mut memory = Memory::default();
    assert!(memory.map_device(100, Device::TextIn));
    assert!(!memory.submit_text(100, b"bad\nline"));
    assert!(!memory.submit_text(100, b"bad\x7f"));
    assert!(memory.submit_text(100, b"ab"));
    assert_eq!(memory.read(100), Ok(97));
    assert_eq!(memory.read(100), Ok(97));
    let mut clone = memory.clone();
    assert_eq!(clone.read_consuming(100), Ok(97));
    assert_eq!(clone.read_consuming(100), Ok(98));
    assert_eq!(clone.read_consuming(100), Ok(10));
    assert_eq!(clone.read_consuming(100), Ok(0));
    assert_eq!(memory.read(100), Ok(97));
    assert!(clone.submit_text(100, &vec![b'x'; TEXT_CAPACITY - 1]));
    let before = clone.clone();
    assert!(!clone.submit_text(100, b""));
    assert_eq!(clone, before);
    assert!(!clone.submit_text(100, &vec![b'x'; TEXT_CAPACITY]));
    assert!(clone.write(100, 1).is_err());
    assert_eq!(clone, before);
}

#[test]
fn output_limits_access_and_snapshots() {
    let mut m = Memory::default();
    assert!(m.map_device(200, Device::TextOut));
    assert!(m.read(200).is_err());
    for bad in [0, 9, 11, 31, 127, u32::MAX] {
        let before = m.clone();
        assert!(m.write(200, bad).is_err());
        assert_eq!(m, before);
    }
    for _ in 0..TEXT_CAPACITY { m.write(200, b'A' as u32).unwrap(); }
    let original = m.clone();
    m.write(200, 10).unwrap();
    assert_eq!(m.text_bytes(200).unwrap().len(), TEXT_CAPACITY);
    assert_eq!(*m.text_bytes(200).unwrap().back().unwrap(), 10);
    assert!(m.text_truncated(200));
    assert!(!original.text_truncated(200));
    assert_eq!(*original.text_bytes(200).unwrap().back().unwrap(), b'A');
}

#[test]
fn load_and_store_commit_only_to_successful_next_state() {
    let mut cpu = Cpu::default();
    assert!(cpu.memory.map_device(100, Device::TextIn));
    assert!(cpu.memory.map_device(101, Device::TextOut));
    assert!(cpu.memory.submit_text(100, b"X"));
    cpu.a = 100;
    let next = Load { dst: Register::B, src: Register::A }.execute(&cpu).unwrap();
    assert_eq!(next.b, b'X' as u32);
    assert_eq!(cpu.memory.read(100), Ok(b'X' as u32));
    assert_eq!(next.memory.read(100), Ok(10));
    let mut next = next;
    next.a = 101;
    let written = Store { dst: Register::A, src: Register::B }.execute(&next).unwrap();
    assert_eq!(written.memory.text_bytes(101).unwrap().iter().copied().collect::<Vec<_>>(), b"X");
    assert!(next.memory.text_bytes(101).unwrap().is_empty());
    next.b = 0;
    let before = next.clone();
    assert!(Store { dst: Register::A, src: Register::B }.execute(&next).is_err());
    assert_eq!(next, before);
}
