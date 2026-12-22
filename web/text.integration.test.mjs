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
  for (const d of p.devices) {
    for (let i = 0; i < (d.width || 1); i++) assert.equal(cpu.device_add(d.address + i, kinds[d.kind]), 1);
    if (d.handler !== undefined) assert.equal(cpu.device_handler(d.address, d.handler), 1);
  }
  return p;
}
function send(address, char) {
  cpu.text_stage_clear();
  assert.equal(cpu.text_stage_push(char.charCodeAt(0)), 1);
  return cpu.text_submit(address);
}

test('fixed cells and one-character input work through assembled wasm', () => {
  load(`@io:textin keys, 30000
@io:textout screen, 30001, 3
MOVI A, keys
MOVI C, 30003
LOAD B, A
STORE C, B
MOVI B, 'Z'
MOVI C, screen
STORE C, B`);
  assert.equal(send(30000, 'H'), 1);
  assert.equal(send(30000, 'i'), 0);
  assert.equal(cpu.memory_read(30000), 72);
  assert.equal(cpu.memory_read(30000), 72);
  for (let i = 0; i < 7; i++) assert.equal(cpu.step(), 1);
  assert.equal(cpu.text_byte(30001, 0), 90);
  assert.equal(cpu.text_byte(30002, 0), 0);
  assert.equal(cpu.text_byte(30003, 0), 72);
  assert.equal(cpu.text_length(30000), 0);
  cpu.reset(); assert.equal(cpu.text_length(30003), 0);
});

test('fetch failures do not consume input; wrong directions fault', () => {
  load('@io:textin keys, 1\nJMP 1\n#2\nNOP');
  assert.equal(send(1, 'x'), 1);
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 2);
  assert.equal(cpu.pc(), 1); assert.equal(cpu.text_byte(1, 0), 120);
  load('@io:textout out, 100, 2\nMOVI A, out\nLOAD B, A');
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 3); assert.equal(cpu.pc(), 1);
  load('@io:textin inp, 100\nMOVI A, inp\nMOVI B, 65\nSTORE A, B');
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 3);
});

test('interrupts service switch and text input, preserve return state, and stop at end', () => {
  load(`@io:switch button, 100, on_switch
@io:textin keys, 101, on_key
@asm:stack
ENABLEINT
loop: JMP loop
on_switch: MOVI A, 7
IRET
on_key: MOVI B, keys
LOAD C, B
IRET`);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 1);
  assert.equal(cpu.device_set_switch(100, 1), 1);
  assert.equal(send(101, 'Q'), 1);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 2);
  assert.equal(cpu.step(), 1); assert.equal(cpu.register_a(), 7);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 1);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 4);
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 1); assert.equal(cpu.register_c(), 81);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 1);
  assert.equal(cpu.register_sp(), 32768); assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 1);
  load('@io:switch x, 100, 0\n@asm:stack\nENABLEINT');
  assert.equal(cpu.step(), 1); assert.equal(cpu.device_set_switch(100, 1), 1); assert.equal(cpu.step(), 0);
});

test('assembler validates cell ranges and interrupt declarations', () => {
  for (const src of [
    '@io:textout x, 32767, 2\nNOP', '@io:textout x, 5, 0\nNOP',
    '@io:textout x, 5, 3\n@io:lamp y, 7\nNOP', '@io:textout x, 1, 2\nNOP\nNOP',
    '@io:textout x, 31743, 2\n@asm:stack\nNOP', '@io:textin x, 100, h\nh: NOP',
    '@io:switch x, 100, 101\n@asm:stack\nNOP', '@io:lamp x, 100, 0\nNOP',
    '@asm:interrupt x, 0\nNOP', 'EI', 'DI', 'CP'
  ]) assert.throws(() => assemble(src, cpu.encode), /Line/);
  const p = assemble('@io:textout x, 5, 2\n@io:textin y, 7, handler\n@asm:stack\nhandler: IRET', cpu.encode);
  assert.deepEqual(p.devices, [{kind:'textout',name:'x',address:5,width:2}, {kind:'textin',name:'y',address:7,handler:0}]);
});
