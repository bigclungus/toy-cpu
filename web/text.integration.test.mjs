import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { assemble } from './assembler.mjs';

const bytes = await readFile(new URL('./target/wasm32-unknown-unknown/release/toy_cpu_web.wasm', import.meta.url));
const { instance } = await WebAssembly.instantiate(bytes);
const cpu = instance.exports;
const kinds = { lamp: 1, switch: 2, textout: 3, textin: 4 };
function load(source) {
  const p = assemble(source, cpu.encode);
  cpu.reset();
  if (p.stackEnabled) assert.equal(cpu.enable_stack(), 1);
  for (const word of p.words) assert.equal(cpu.append(word), 1);
  for (const d of p.devices) assert.equal(cpu.device_add(d.address, kinds[d.kind]), 1);
}
function send(address, line) {
  cpu.text_stage_clear();
  for (const c of line) assert.equal(cpu.text_stage_push(c.charCodeAt(0)), 1);
  return cpu.text_submit(address);
}
function text(address) {
  return Array.from({length: cpu.text_length(address)}, (_, i) => String.fromCharCode(cpu.text_byte(address, i))).join('');
}

test('assembled input and output work together, inspection is non-consuming and reload resets', () => {
  load(`@io:textin keys, 30000
@io:textout screen, 30001
MOVI A, keys
MOVI C, screen
loop: LOAD B, A
STORE C, B
JMP loop`);
  assert.equal(send(30000, 'Hi'), 1);
  assert.equal(cpu.memory_read(30000), 72);
  assert.equal(cpu.memory_read(30000), 72);
  for (let i = 0; i < 11; i++) assert.equal(cpu.step(), 1);
  assert.equal(text(30001), 'Hi\n');
  assert.equal(cpu.text_length(30000), 0);
  assert.equal(cpu.step(), 1); // empty input reads zero
  assert.equal(cpu.register_b(), 0);
  const pc = cpu.pc();
  assert.equal(cpu.step(), 3); // zero cannot be written to output
  assert.equal(cpu.pc(), pc);
  assert.equal(text(30001), 'Hi\n');
  cpu.reset();
  assert.equal(cpu.text_length(30000), 0);
  assert.equal(cpu.text_length(30001), 0);
});

test('fetch failures do not consume input; wrong directions fault', () => {
  load('@io:textin keys, 1\nJMP 1\n#2\nNOP');
  assert.equal(send(1, 'x'), 1);
  assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 2);
  assert.equal(cpu.pc(), 1);
  assert.equal(text(1), 'x\n');
  load('@io:textout out, 100\nMOVI A, out\nLOAD B, A');
  assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 3);
  assert.equal(cpu.pc(), 1);
  load('@io:textin inp, 100\nMOVI A, inp\nMOVI B, 65\nSTORE A, B');
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 3);
  assert.equal(cpu.pc(), 2);
});

test('whole-line limit and assembler device collision rules', () => {
  load('@io:textin inp, 100\nNOP');
  assert.equal(send(100, 'x'.repeat(4095)), 1);
  assert.equal(cpu.text_length(100), 4096);
  assert.equal(send(100, ''), 0);
  assert.equal(cpu.text_length(100), 4096);
  assert.equal(cpu.text_stage_push(10), 0);
  for (const src of ['@io:textin x, 0\nNOP', '@io:textout x, 2\n@io:lamp y, 2', '@io:textin x, 31744\n@asm:stack', 'NOP\n@io:textout x, 3']) assert.throws(() => assemble(src, cpu.encode), /Line/);
  assert.deepEqual(assemble('@io:TEXTout x, 5\n@io:textin y, 6\nNOP', cpu.encode).devices.map(d => d.kind), ['textout', 'textin']);
});
