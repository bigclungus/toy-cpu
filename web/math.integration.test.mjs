import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { assemble } from './assembler.mjs';

const bytes = await readFile(new URL('./target/wasm32-unknown-unknown/release/toy_cpu_web.wasm', import.meta.url));
const { instance } = await WebAssembly.instantiate(bytes);
const cpu = instance.exports;
function load(source) {
  const { words } = assemble(source, cpu.encode);
  cpu.reset();
  for (const word of words) assert.equal(cpu.append(word), 1);
}
const state = () => [cpu.register_s(), cpu.register_a(), cpu.register_b(), cpu.register_c(), cpu.pc(), cpu.register_sp()].map(n => n >>> 0);

test('new instructions assemble and encode every register pair, reject invalid syntax', () => {
  for (const [name, opcode] of Object.entries({MUL:22, DIV:23, SHL:24, SHR:25, ROL:26, ROR:27})) {
    for (const [i, dst] of ['A','B','C','S','PC','SP'].entries()) {
      for (const [j, src] of ['A','B','C','S','PC','SP'].entries()) {
        const word = assemble(`${name.toLowerCase()} ${dst}, ${src}`, cpu.encode).words[0];
        assert.equal(word & 255, opcode);
        assert.equal(word, cpu.encode(opcode, i, j) >>> 0);
        assert.equal(cpu.valid_instruction(word), 1);
        assert.equal(cpu.valid_instruction(word | (1 << 14)), 0);
      }
    }
    for (const syntax of [name, `${name} A`, `${name} A, 1`, `${name} A, B, C`]) assert.throws(() => assemble(syntax, cpu.encode), /Line 1/);
  }
});

test('assembled program exercises all new operations in WASM', () => {
  load('MOVI A, 21\nMOVI B, 4\nMUL A, B\nDIV A, B\nMOVI B, 1\nSHL A, B\nSHR A, B\nROL A, B\nROR A, B');
  for (let i = 0; i < 9; i++) assert.equal(cpu.step(), 1);
  assert.deepEqual(state(), [0, 21, 1, 0, 9, 0]);
  assert.equal(cpu.step(), 0);
});

test('overflow advances and can branch, zero division stops without mutation', () => {
  load('MOVI A, 0x3fffff\nMOVI B, 2048\nMUL A, B\nJO target\nMOVI C, 1\ntarget: DIV A, C');
  assert.equal(cpu.step(), 1); assert.equal(cpu.step(), 1);
  assert.equal(cpu.step(), 4);
  assert.deepEqual(state(), [2, 0x3fffff, 2048, 0, 3, 0]);
  assert.equal(cpu.step(), 1); assert.equal(cpu.pc(), 5);
  const before = state();
  assert.equal(cpu.step(), 10);
  assert.deepEqual(state(), before);
});

test('32-bit shift and rotate counts 0, 31, 32, 33 and huge', () => {
  for (const [count, left, right, rol, ror] of [
    [0, 0x80000001, 0x80000001, 0x80000001, 0x80000001],
    [31, 0x80000000, 1, 0xc0000000, 3],
    [32, 0, 0, 0x80000001, 0x80000001],
    [33, 0, 0, 3, 0xc0000000],
    [0xffffffff, 0, 0, 0xc0000000, 3],
  ]) {
    for (const [op, expected] of [['SHL', left], ['SHR', right], ['ROL', rol], ['ROR', ror]]) {
      load(`MOVI C, value\nLOAD A, C\nMOVI C, count\nLOAD B, C\n${op} A, B\nJMP end\nvalue: @asm:data 0x80000001\ncount: @asm:data ${count}\nend: NOP`);
      for (let i = 0; i < 5; i++) assert.equal(cpu.step(), 1);
      assert.equal(cpu.register_a() >>> 0, expected >>> 0, `${op} ${count}`);
    }
  }
});
