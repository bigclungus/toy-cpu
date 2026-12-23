import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { assemble } from './assembler.js';
import { instantiateCpu } from './cpu.js';

test('HALT assembles, stops WASM execution and interrupts, and reset allows a fresh run', async () => {
  const cpu = await instantiateCpu(await readFile(new URL('./toy_cpu_web.wasm', import.meta.url)));
  const source = `@io:switch button, 100, handler
@asm:stack
ENABLEINT
halt
MOVI A, 99
handler: MOVI B, 7
IRET`;
  const program = assemble(source, cpu.encode);
  assert.deepEqual(program.words.slice(0, 3), [28, 31, 2 | (99 << 10)]);
  assert.throws(() => assemble('HALT A', cpu.encode), /takes no operands/);
  assert.equal(cpu.encode(31, 1, 0), 0);
  assert.equal(cpu.valid_instruction(31), 1);
  assert.equal(cpu.valid_instruction(31 | (1 << 8)), 0);
  cpu.reset();
  assert.equal(cpu.enable_stack(), 1);
  for (const word of program.words) assert.equal(cpu.append(word), 1);
  assert.equal(cpu.device_add(100, 2), 1);
  assert.equal(cpu.device_handler(100, 3), 1);
  assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 12);
  assert.equal(cpu.pc(), 1);
  assert.equal(cpu.device_set_switch(100, 1), 1);
  assert.equal(cpu.step(), 12);
  assert.equal(cpu.step(), 12);
  assert.equal(cpu.pc(), 1);
  assert.equal(cpu.register_a(), 0);
  assert.equal(cpu.register_b(), 0);
  assert.equal(cpu.register_sp(), 32768);
  cpu.reset();
  assert.equal(cpu.append(cpu.encode(2, 0, 5)), 1);
  assert.equal(cpu.step(), 1);
  assert.equal(cpu.register_a(), 5);
});
