use toy_cpu::*;

fn stack() -> Cpu { let mut c = Cpu::default(); assert!(c.enable_stack()); c }

#[test]
fn stack_lifo_aliases_and_snapshots() {
    let c = Cpu { a: 12, b: 34, s: 7, pc: 10, ..stack() };
    let a = Push { reg: Register::A }.execute(&c).unwrap();
    let b = Push { reg: Register::B }.execute(&a).unwrap();
    assert_eq!((c.sp, c.memory.read(STACK_TOP-1)), (STACK_TOP, Ok(0)));
    assert_eq!((a.sp, a.memory.read(STACK_TOP-1)), (STACK_TOP-1, Ok(12)));
    let popped = Pop { reg: Register::S }.execute(&b).unwrap();
    assert_eq!((popped.s, popped.sp, popped.pc), (34, STACK_TOP-1, 13));
    let popped = Pop { reg: Register::C }.execute(&popped).unwrap();
    assert_eq!((popped.c, popped.sp), (12, STACK_TOP));
    let pushed_sp = Push { reg: Register::SP }.execute(&c).unwrap();
    assert_eq!(pushed_sp.memory.read(STACK_TOP-1), Ok(STACK_TOP));
    let popped_sp = Pop { reg: Register::SP }.execute(&pushed_sp).unwrap();
    assert_eq!(popped_sp.sp, STACK_TOP);
    let pushed_pc = Push { reg: Register::PC }.execute(&c).unwrap();
    let popped_pc = Pop { reg: Register::PC }.execute(&pushed_pc).unwrap();
    assert_eq!(popped_pc.pc, 11);
    let mut corrupt = pushed_sp.clone();
    corrupt.memory.write(corrupt.sp, 2).unwrap();
    let corrupt = Pop { reg: Register::SP }.execute(&corrupt).unwrap();
    assert_eq!(corrupt.sp, 2);
    assert_eq!(Push { reg: Register::A }.execute(&corrupt), Err(InstructionExecutionError::InvalidStackPointer(2)));
}

#[test]
fn boundaries_and_device_collision() {
    let c = Cpu::default();
    assert_eq!(Push { reg: Register::A }.execute(&c), Err(InstructionExecutionError::StackDisabled));
    assert_eq!(Ret.execute(&c), Err(InstructionExecutionError::StackDisabled));
    let mut c = stack();
    assert_eq!(Pop { reg: Register::A }.execute(&c), Err(InstructionExecutionError::StackUnderflow));
    for _ in 0..1024 { c = Push { reg: Register::SP }.execute(&c).unwrap(); }
    assert_eq!(c.sp, STACK_BOTTOM);
    let before = c.clone();
    assert_eq!(Push { reg: Register::A }.execute(&c), Err(InstructionExecutionError::StackOverflow));
    assert_eq!(Call { target: 0 }.execute(&c), Err(InstructionExecutionError::StackOverflow));
    assert_eq!(c, before);
    for _ in 0..1024 { c = Pop { reg: Register::A }.execute(&c).unwrap(); }
    assert_eq!(c.sp, STACK_TOP);
    c.sp = STACK_TOP + 1;
    assert_eq!(Ret.execute(&c), Err(InstructionExecutionError::InvalidStackPointer(STACK_TOP+1)));
    assert!(!c.memory.map_device(STACK_BOTTOM, Device::Lamp(false)));
    assert!(c.memory.map_device(STACK_BOTTOM-1, Device::Lamp(false)));
    let mut c = Cpu::default();
    assert!(c.memory.map_device(STACK_TOP-1, Device::Switch(false)));
    let before = c.clone();
    assert!(!c.enable_stack());
    assert_eq!(c, before);
}

#[test]
fn nested_calls_and_invalid_returns_are_atomic() {
    let c = Cpu { pc: 3, s: 0xaa, ..stack() };
    let c = Call { target: 10 }.execute(&c).unwrap();
    assert_eq!((c.pc, c.sp, c.s, c.memory.read(c.sp)), (10, STACK_TOP-1, 0xaa, Ok(4)));
    let c = Call { target: 20 }.execute(&c).unwrap();
    let c = Ret.execute(&c).unwrap();
    assert_eq!((c.pc, c.sp, c.s), (11, STACK_TOP-1, 0xaa));
    let mut c = Ret.execute(&c).unwrap();
    assert_eq!((c.pc, c.sp), (4, STACK_TOP));
    c.sp -= 1;
    c.memory.write(c.sp, STACK_TOP).unwrap();
    let before = c.clone();
    assert_eq!(Ret.execute(&c), Err(InstructionExecutionError::InvalidReturnAddress(STACK_TOP)));
    assert_eq!(c, before);
}

#[test]
fn extended_registers_encoding_and_pc_semantics() {
    use Register::*;
    let regs = [A,B,C,S,PC,SP];
    for dst in regs { for src in regs {
        let words = [EncodedInstruction::Move(Move { dst, src }), EncodedInstruction::Add(Add { dst, src }), EncodedInstruction::Subtract(Subtract { dst, src }), EncodedInstruction::Load(Load { dst, src }), EncodedInstruction::Store(Store { dst, src }), EncodedInstruction::Compare(Compare { dst, src }), EncodedInstruction::And(And { dst, src }), EncodedInstruction::Or(Or { dst, src }), EncodedInstruction::Xor(Xor { dst, src })];
        for ins in words { assert_eq!(EncodedInstruction::decode(ins.encode().unwrap()), Ok(ins)); }
    }}
    for reg in regs {
        for ins in [EncodedInstruction::MoveImmediate(MoveImmediate { dst: reg, value: 0x3fffff }), EncodedInstruction::Push(Push { reg }), EncodedInstruction::Pop(Pop { reg })] { assert_eq!(EncodedInstruction::decode(ins.encode().unwrap()), Ok(ins)); }
    }
    for ins in [EncodedInstruction::Call(Call { target: 32767 }), EncodedInstruction::Ret] { assert_eq!(EncodedInstruction::decode(ins.encode().unwrap()), Ok(ins)); }
    assert_eq!(EncodedInstruction::Move(Move { dst: A, src: B }).encode(), Ok(3 | (1 << 10)));
    assert_eq!(EncodedInstruction::MoveImmediate(MoveImmediate { dst: C, value: 42 }).encode(), Ok(2 | (2 << 8) | (42 << 10)));
    let c = Cpu { a: 10, pc: 7, sp: 5, ..Cpu::default() };
    assert_eq!(MoveImmediate { dst: PC, value: 10 }.execute(&c).unwrap().pc, 11);
    assert_eq!(Move { dst: PC, src: SP }.execute(&c).unwrap().pc, 6);
    assert_eq!(Add { dst: PC, src: A }.execute(&c).unwrap().pc, 18);
    assert_eq!(Move { dst: SP, src: PC }.execute(&c).unwrap().sp, 7);
    assert_eq!(MoveImmediate { dst: PC, value: Word::MAX }.execute(&c).unwrap().pc, 0);
    for word in [3 | (2 << 8) | (1 << 12), 3 | (2 << 10) | (1 << 13), 16 | (1 << 8), 18 | (6 << 8), 21 | (1 << 8)] { assert!(EncodedInstruction::decode(word).is_err()); }
}
