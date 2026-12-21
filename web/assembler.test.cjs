const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('web/app.js', 'utf8');
const parser = source.slice(source.indexOf('function parse('), source.indexOf('\nfunction loadProgram('));
const context = vm.createContext({ cpu: { encode: (op, dst, operand) => op | (dst << 8) | (operand << (op >= 9 && op <= 11 || op === 15 ? 8 : 10)) } });
vm.runInContext(`const ops = { NOP:1, MOVI:2, MOV:3, ADD:4, SUB:5, LOAD:6, STORE:7, CMP:8, JMP:9, JE:10, JNE:11, AND:12, OR:13, XOR:14, JO:15 }; const registers = { A:0, B:1, C:2, S:3 }; ${parser}`, context);
const parse = input => Array.from(context.parse(input));

test('binary and hexadecimal literals in all numeric contexts', () => {
  assert.deepEqual(parse('#0B10\nword 0XfF\nmovi a, 0b0011\njmp 0x10'), [0, 0, 255, 2 | (3 << 10), 9 | (16 << 8)]);
  assert.deepEqual(parse('word 0xffffffff\nword 0B101\nword 123'), [0xffffffff, 5, 123]);
  for (const s of ['word 0b102', 'word 0x', 'word 4294967296', 'movi a, 0x400000', '#0x8000', 'jmp 0b1000000000000000']) assert.throws(() => parse(s), /Line 1/);
});

test('JO accepts numeric and forward label addresses', () => {
  assert.deepEqual(parse('jo end\njo 0x7\nend: nop'), [15 | (2 << 8), 15 | (7 << 8), 1]);
  for (const input of ['jo', 'jo missing', 'jo 32768', 'jo a, b']) assert.throws(() => parse(input), /Line 1/);
});

test('MOVI resolves label addresses as immediates', () => {
  assert.deepEqual(parse('movi a, data\ndata:'), [2 | (1 << 10)]);
  assert.deepEqual(parse('start: nop\nmovi b, StArT\nmovi c, end\n#10\nend: nop'), [1, 2 | (1 << 8), 2 | (2 << 8) | (10 << 10), 0, 0, 0, 0, 0, 0, 0, 1]);
  assert.deepEqual(parse('movi a, 0x3fffff\nmovi b, 0b10'), [(2 | (0x3fffff << 10)) >>> 0, 2 | (1 << 8) | (2 << 10)]);
  assert.throws(() => parse('movi a, missing'), /Line 1: unknown label missing/i);
  assert.throws(() => parse('movi a, "data"\ndata:'), /Line 1:/);
  assert.throws(() => parse('movi a, 0x400000'), /Line 1:/);
});

test('forward and backward case insensitive labels and directives', () => {
  assert.deepEqual(parse('jmp End\nloop: and a, b\njne LOOP\n#0x8\nend: xor b, c\nje loop'), [9 | 8 << 8, 12 | 1 << 10, 11 | 1 << 8, 0, 0, 0, 0, 0, 14 | 1 << 8 | 2 << 10, 10 | 1 << 8]);
  assert.deepEqual(parse('start:\nor a, b\njmp start'), [13 | 1 << 10, 9]);
  assert.throws(() => parse('x: nop\nX: nop'), /Line 2: duplicate label/i);
  assert.throws(() => parse('jmp missing'), /Line 1: unknown label/i);
  assert.throws(() => parse('#2\nnop\n#1'), /Line 3/);
});
