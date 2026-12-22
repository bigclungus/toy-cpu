use toy_cpu::{Cpu, Device, Instruction, Load, Memory, Register, Store};

#[test]
fn single_character_input_drops_new_and_consumes_atomically() {
    let mut m = Memory::default();
    assert!(m.map_device(100, Device::TextIn));
    for bad in [&b""[..], &b"ab"[..], &b"\x7f"[..]] { assert!(!m.submit_text(100, bad)); }
    assert!(m.submit_text(100, b"a"));
    assert!(!m.submit_text(100, b"b"));
    assert_eq!(m.read(100), Ok(97));
    assert_eq!(m.read(100), Ok(97));
    let mut clone = m.clone();
    assert_eq!(clone.read_consuming(100), Ok(97));
    assert_eq!(clone.read_consuming(100), Ok(0));
    assert_eq!(m.read(100), Ok(97));
    assert!(clone.submit_text(100, b"\n"));
    assert_eq!(clone.read_consuming(100), Ok(10));
    assert!(clone.write(100, 1).is_err());
}

#[test]
fn fixed_output_cells_overwrite_clear_and_preserve_snapshots() {
    let mut m = Memory::default();
    for address in 200..203 { assert!(m.map_device(address, Device::TextOut)); }
    assert!(m.read(200).is_err());
    for bad in [9, 10, 31, 127, u32::MAX] {
        let before = m.clone(); assert!(m.write(200, bad).is_err()); assert_eq!(m, before);
    }
    m.write(202, b'Z' as u32).unwrap();
    m.write(200, b'A' as u32).unwrap();
    let original = m.clone();
    m.write(200, b'B' as u32).unwrap();
    assert_eq!(m.text_cell(200), Some(b'B'));
    assert_eq!(m.text_cell(201), None);
    assert_eq!(m.text_cell(202), Some(b'Z'));
    assert_eq!(original.text_cell(200), Some(b'A'));
    m.write(202, 0).unwrap();
    assert_eq!(m.text_cell(202), None);
}

#[test]
fn load_and_store_commit_only_to_successful_next_state() {
    let mut cpu = Cpu::default();
    assert!(cpu.memory.map_device(100, Device::TextIn));
    assert!(cpu.memory.map_device(101, Device::TextOut));
    assert!(cpu.memory.submit_text(100, b"X"));
    cpu.a = 100;
    let mut next = Load { dst: Register::B, src: Register::A }.execute(&cpu).unwrap();
    assert_eq!(next.b, b'X' as u32);
    assert_eq!(cpu.memory.read(100), Ok(b'X' as u32));
    assert_eq!(next.memory.read(100), Ok(0));
    next.a = 101;
    let written = Store { dst: Register::A, src: Register::B }.execute(&next).unwrap();
    assert_eq!(written.memory.text_cell(101), Some(b'X'));
    assert_eq!(next.memory.text_cell(101), None);
    next.b = 10;
    let before = next.clone();
    assert!(Store { dst: Register::A, src: Register::B }.execute(&next).is_err());
    assert_eq!(next, before);
}
