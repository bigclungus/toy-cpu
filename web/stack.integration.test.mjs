import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { assemble } from './assembler.mjs';

const bytes = await readFile(new URL('./target/wasm32-unknown-unknown/release/toy_cpu_web.wasm', import.meta.url));
const { instance } = await WebAssembly.instantiate(bytes);
const cpu = instance.exports;
function load(source) {
  const program = assemble(source, cpu.encode);
  cpu.reset();
  if (program.stackEnabled) assert.equal(cpu.enable_stack(), 1);
  for (const word of program.words) assert.equal(cpu.append(word), 1);
  for (const d of program.devices) assert.equal(cpu.device_add(d.address, d.kind === 'lamp' ? 1 : 2), 1);
  return program;
}

test('assembled stack program executes nested calls and returns in the actual wasm', () => {
  load(`@asm:stack
MOVI A, 42
CALL first
JMP end
first: PUSH A
MOVI A, 9
CALL second
POP C
RET
second: PUSH SP
POP B
RET
end: NOP`);
  assert.equal(cpu.register_sp(), 32768);
  for (let i=0; i<12; i++) assert.equal(cpu.step(), 1, `step ${i}`);
  assert.equal(cpu.step(), 0);
  assert.equal(cpu.register_a(), 9);
  assert.equal(cpu.register_c(), 42);
  assert.equal(cpu.register_b(), 32765);
  assert.equal(cpu.register_sp(), 32768);
});

test('stack faults, invalid return and writable PC and SP through assembler', () => {
  load('@asm:stack\nPOP PC');
  const before = [cpu.pc(), cpu.register_sp(), cpu.register_s()];
  assert.equal(cpu.step(), 7);
  assert.deepEqual([cpu.pc(), cpu.register_sp(), cpu.register_s()], before);
  load('PUSH A');
  assert.equal(cpu.register_sp(), 0);
  assert.equal(cpu.step(), 5);
  load('@asm:stack\nMOVI SP, 1\nPUSH PC');
  assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 8);
  assert.equal(cpu.pc(), 1);
  load('@asm:stack\nMOVI A, 32768\nPUSH A\nRET');
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 9); assert.equal(cpu.register_sp(), 32767); assert.equal(cpu.pc(), 2);
  load('MOVI PC, 1\nMOVI A, 9\nMOVI B, 7');
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 2);
  assert.equal(cpu.step(), 1); assert.equal(cpu.register_b(), 7);
});

test('loader enforces stack device collisions before and after setup', () => {
  cpu.reset();
  assert.equal(cpu.device_add(31744, 1), 1);
  assert.equal(cpu.enable_stack(), 0);
  cpu.reset();
  assert.equal(cpu.enable_stack(), 1);
  assert.equal(cpu.device_add(32767, 1), 0);
  assert.equal(cpu.device_add(31743, 1), 1);
  cpu.reset();
  assert.equal(cpu.register_sp(), 0);
});
