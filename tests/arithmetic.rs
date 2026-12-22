use toy_cpu::*;

fn binary(opcode: u8, dst: Register, src: Register) -> EncodedInstruction {
    match opcode {
        22 => EncodedInstruction::Multiply(Multiply { dst, src }),
        23 => EncodedInstruction::Divide(Divide { dst, src }),
        24 => EncodedInstruction::ShiftLeft(ShiftLeft { dst, src }),
        25 => EncodedInstruction::ShiftRight(ShiftRight { dst, src }),
        26 => EncodedInstruction::RotateLeft(RotateLeft { dst, src }),
        27 => EncodedInstruction::RotateRight(RotateRight { dst, src }),
        _ => panic!("bad opcode"),
    }
}

#[test]
fn new_encodings_roundtrip_all_registers_and_reject_bad_fields() {
    use Register::*;
    for op in 22..=27 {
        for dst in [A, B, C, S, PC, SP] {
            for src in [A, B, C, S, PC, SP] {
                let instruction = binary(op, dst, src);
                let word = instruction.encode().unwrap();
                assert_eq!(EncodedInstruction::decode(word), Ok(instruction));
                assert_eq!(EncodedInstruction::decode(word | (1 << 14)), Err(DecodeError::ReservedBits));
            }
        }
        assert_eq!(EncodedInstruction::decode(op as u32 | 2 << 8 | 1 << 12), Err(DecodeError::InvalidRegister));
        assert_eq!(EncodedInstruction::decode(op as u32 | 3 << 10 | 1 << 13), Err(DecodeError::InvalidRegister));
    }
    // Existing wire encodings stay unchanged.
    assert_eq!(EncodedInstruction::Add(Add { dst: B, src: C }).encode(), Ok(4 | 1 << 8 | 2 << 10));
    assert_eq!(EncodedInstruction::MoveImmediate(MoveImmediate { dst: A, value: 0x3f_ffff }).encode(), Ok(2 | 0x3f_ffff << 10));
}

#[test]
fn multiply_divide_results_faults_and_flags() {
    use Register::*;
    let cpu = Cpu { a: 21, b: 4, s: 0x83, pc: 9, ..Cpu::default() };
    let result = Multiply { dst: A, src: B }.execute(&cpu).unwrap();
    assert_eq!((result.a, result.s, result.pc), (84, 0x81, 10));
    let result = Divide { dst: A, src: B }.execute(&cpu).unwrap();
    assert_eq!((result.a, result.s, result.pc), (5, 0x81, 10));
    let result = Multiply { dst: A, src: A }.execute(&cpu).unwrap();
    assert_eq!(result.a, 441);
    let result = Divide { dst: A, src: A }.execute(&cpu).unwrap();
    assert_eq!(result.a, 1);
    let overflow = Cpu { a: u32::MAX, b: 2, s: 0x81, pc: 9, ..Cpu::default() };
    let Err(InstructionExecutionError::ArithmeticOverflow(next)) = (Multiply { dst: A, src: B }).execute(&overflow) else { panic!("expected overflow"); };
    assert_eq!((next.a, next.b, next.s, next.pc), (u32::MAX, 2, 0x83, 10));
    assert_eq!(overflow.s, 0x81);
    let zero = Cpu { b: 0, ..cpu.clone() };
    assert_eq!(Divide { dst: A, src: B }.execute(&zero), Err(InstructionExecutionError::DivisionByZero));
    assert_eq!((zero.a, zero.s, zero.pc), (21, 0x83, 9));
    let s_dst = Cpu { s: 6, a: 2, ..Cpu::default() };
    assert_eq!(Divide { dst: S, src: A }.execute(&s_dst).unwrap().s, 1);
    let s_overflow = Cpu { s: u32::MAX - 2, a: 2, ..Cpu::default() };
    let Err(InstructionExecutionError::ArithmeticOverflow(next)) = (Multiply { dst: S, src: A }).execute(&s_overflow) else { panic!("expected overflow"); };
    assert_eq!(next.s, u32::MAX);
    let pc = Cpu { pc: 10, a: 2, ..Cpu::default() };
    assert_eq!(Divide { dst: PC, src: A }.execute(&pc).unwrap().pc, 6);
    assert_eq!(Multiply { dst: SP, src: PC }.execute(&Cpu { sp: 3, ..pc }).unwrap().sp, 30);
}

#[test]
fn shifts_rotates_cover_edges_and_special_registers() {
    use Register::*;
    for count in [0, 1, 31, 32, 33, u32::MAX] {
        let cpu = Cpu { a: 0x8000_0001, b: count, s: 0x83, pc: 7, ..Cpu::default() };
        for (opcode, expected) in [
            (24, cpu.a.checked_shl(count).unwrap_or(0)),
            (25, cpu.a.checked_shr(count).unwrap_or(0)),
            (26, cpu.a.rotate_left(count)),
            (27, cpu.a.rotate_right(count)),
        ] {
            let next = binary(opcode, A, B).execute(&cpu).unwrap();
            assert_eq!((next.a, next.s, next.pc), (expected, 0x83, 8), "opcode {opcode}, count {count}");
        }
    }
    let cpu = Cpu { a: 1, s: 3, pc: 7, sp: 33, ..Cpu::default() };
    assert_eq!(ShiftLeft { dst: S, src: A }.execute(&cpu).unwrap().s, 6);
    assert_eq!(RotateLeft { dst: A, src: SP }.execute(&cpu).unwrap().a, 2);
    assert_eq!(ShiftRight { dst: PC, src: A }.execute(&cpu).unwrap().pc, 4);
    assert_eq!(ShiftLeft { dst: A, src: A }.execute(&cpu).unwrap().a, 2);
}
