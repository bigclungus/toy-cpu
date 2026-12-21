const $ = id => document.getElementById(id);
const editor = $('program');
const status = $('status');
const load = $('load');
const step = $('step');
const run = $('run');
const stop = $('stop');
const address = $('address');
const ops = { NOP: 1, MOVI: 2, MOV: 3, ADD: 4, SUB: 5, LOAD: 6, STORE: 7, CMP: 8, JMP: 9, JE: 10, JNE: 11, AND: 12, OR: 13, XOR: 14, JO: 15 };
const registers = { A: 0, B: 1, C: 2, S: 3 };
let cpu;
let length = 0;
let ready = false;
let running = false;
let loaded = false;
let lineAddresses = [];
const gutter = $('gutter');
const highlights = $('highlights');

function updateLines() {
  const current = loaded && cpu ? cpu.pc() >>> 0 : null;
  const rows = editor.value.split(/\r?\n/);
  gutter.replaceChildren();
  highlights.replaceChildren();
  for (let i = 0; i < rows.length; i++) {
    const active = lineAddresses[i] !== undefined && lineAddresses[i] === current;
    const number = document.createElement('div');
    number.textContent = lineAddresses[i] === undefined ? '' : lineAddresses[i];
    number.className = active ? 'active' : '';
    gutter.append(number);
    const highlight = document.createElement('div');
    highlight.className = active ? 'active' : '';
    highlights.append(highlight);
  }
  syncScroll();
}

function syncScroll() {
  gutter.style.transform = `translateY(${-editor.scrollTop}px)`;
  highlights.style.transform = `translateY(${-editor.scrollTop}px)`;
}

function disassemble(word) {
  if (!cpu.valid_instruction(word)) return 'Invalid instruction';
  const opcode = word & 0xff;
  if (opcode === 1) return 'NOP';
  if (opcode === 15) return `JO ${word >>> 8}`;
  if (opcode >= 9 && opcode <= 11) return `${['JMP', 'JE', 'JNE'][opcode - 9]} ${word >>> 8}`;
  const dst = ['A', 'B', 'C', 'S'][(word >>> 8) & 3];
  const operand = opcode === 2 ? word >>> 10 : ['A', 'B', 'C', 'S'][(word >>> 10) & 3];
  return `${['', 'NOP', 'MOVI', 'MOV', 'ADD', 'SUB', 'LOAD', 'STORE', 'CMP', 'JMP', 'JE', 'JNE', 'AND', 'OR', 'XOR'][opcode]} ${dst}, ${operand}`;
}

function render(message) {
  for (const name of ['s', 'a', 'b', 'c']) $(name).textContent = cpu[`register_${name}`]() >>> 0;
  $('pc').textContent = cpu.pc() >>> 0;
  const addr = address.value;
  const n = Number(addr);
  if (addr !== '' && Number.isInteger(n) && n >= 0 && n < 32768) {
    const word = cpu.memory_read(n) >>> 0;
    $('memory').textContent = `Memory[${n}] = ${word} (${disassemble(word)})`;
  } else {
    $('memory').textContent = 'Enter a valid word address (0 to 32767).';
  }
  status.textContent = message;
  updateLines();
  load.disabled = running;
  step.disabled = run.disabled = !ready || running || (cpu.pc() >>> 0) >= length;
  stop.disabled = !running;
  editor.disabled = running;
}

function parse(source, addresses = []) {
  const words = [];
  let cursor = 0;
  function number(text, max) {
    if (!/^(?:[0-9]+|0x[0-9a-f]+|0b[01]+)$/i.test(text)) throw new Error('expected an unsigned decimal, hexadecimal or binary number');
    const value = Number(text);
    if (!Number.isSafeInteger(value) || value > max) throw new Error(`number must be between 0 and ${max}`);
    return value;
  }
  function reg(text) {
    const name = text?.toUpperCase();
    if (!Object.hasOwn(registers, name)) throw new Error('expected register S, A, B or C');
    return registers[name];
  }
  const lines = source.split(/\r?\n/);
  const labels = new Map();
  function valueOrLabel(text, max) {
    if (!/^[a-z_][a-z0-9_]*$/i.test(text)) return number(text, max);
    const value = labels.get(text.toUpperCase());
    if (value === undefined) throw new Error(`unknown label ${text}`);
    if (value > max) throw new Error(`number must be between 0 and ${max}`);
    return value;
  }
  // First pass collects absolute addresses, including forward references.
  for (const [index, raw] of lines.entries()) {
    let line = raw.split(';', 1)[0].trim();
    try {
      const label = /^([a-z_][a-z0-9_]*):/i.exec(line);
      if (label) {
        const name = label[1].toUpperCase();
        if (labels.has(name)) throw new Error(`duplicate label ${label[1]}`);
        if (cursor >= 32768) throw new Error('label is outside memory');
        labels.set(name, cursor);
        line = line.slice(label[0].length).trim();
      }
      if (!line) continue;
      if (line.startsWith('#')) {
        const target = number(line.slice(1), 32767);
        if (target < cursor) throw new Error('address directive cannot move backwards or overlap previous words');
        cursor = target;
      } else {
        if (cursor >= 32768) throw new Error('program exceeds memory (32768 words)');
        cursor++;
      }
    } catch (error) { throw new Error(`Line ${index + 1}: ${error.message}.`); }
  }
  cursor = 0;
  for (const [index, raw] of lines.entries()) {
    const line = raw.split(';', 1)[0].trim().replace(/^[a-z_][a-z0-9_]*:\s*/i, '');
    if (!line) continue;
    try {
      if (line.startsWith('#')) {
        const target = number(line.slice(1), 32767);
        if (target < cursor) throw new Error('address directive cannot move backwards or overlap previous words');
        cursor = target;
        continue;
      }
      const match = /^([a-z]+)(?:\s+(.*))?$/i.exec(line);
      if (!match) throw new Error('invalid syntax');
      const op = match[1].toUpperCase();
      const args = match[2] === undefined ? [] : match[2].split(',').map(s => s.trim());
      let word;
      if (op === 'WORD') {
        if (args.length !== 1) throw new Error('WORD expects one value');
        word = number(args[0], 0xffffffff);
      } else if (op === 'NOP') {
        if (args.length !== 0) throw new Error('NOP takes no operands');
        word = cpu.encode(ops.NOP, 0, 0) >>> 0;
      } else if (['JMP', 'JE', 'JNE', 'JO'].includes(op)) {
        if (args.length !== 1) throw new Error(`${op} expects one address`);
        const target = valueOrLabel(args[0], 32767);
        word = cpu.encode(ops[op], 0, target) >>> 0;
      } else if (Object.hasOwn(ops, op)) {
        if (args.length !== 2) throw new Error(`${op} expects two comma-separated operands`);
        const dst = reg(args[0]);
        const operand = op === 'MOVI' ? valueOrLabel(args[1], 0x3fffff) : reg(args[1]);
        word = cpu.encode(ops[op], dst, operand) >>> 0;
      } else throw new Error(`unknown instruction ${op}`);
      if (cursor >= 32768) throw new Error('program exceeds memory (32768 words)');
      while (words.length < cursor) words.push(0);
      addresses[index] = cursor;
      words.push(word);
      cursor++;
    } catch (error) { throw new Error(`Line ${index + 1}: ${error.message}.`); }
  }
  return words;
}

function loadProgram() {
  try {
    const addresses = [];
    const words = parse(editor.value, addresses);
    lineAddresses = addresses;
    cpu.reset();
    for (const word of words) {
      if (!cpu.append(word)) throw new Error('Could not load program into memory.');
    }
    length = words.length;
    ready = true;
    loaded = true;
    render(length ? `Loaded ${length} word(s).` : 'Program is empty.');
  } catch (error) {
    ready = false;
    loaded = false;
    render(error.message);
  }
}

function executeOne() {
  const result = cpu.step();
  if (result === 2) { ready = false; return 'Invalid instruction in memory.'; }
  if (result === 3) { ready = false; return 'Invalid memory address.'; }
  if (result === 4) { running = false; return 'Arithmetic overflow or underflow. S bit 1 set; step or run to resume.'; }
  if (result === 0 || (cpu.pc() >>> 0) >= length) return 'Program finished.';
  return 'Stepped one instruction.';
}

load.addEventListener('click', loadProgram);
editor.addEventListener('input', () => {
  ready = false;
  loaded = false;
  lineAddresses = [];
  try { parse(editor.value, lineAddresses); } catch (_) { /* Keep addresses through the last valid line. */ }
  render('Program changed. Load it before executing.');
});
editor.addEventListener('scroll', syncScroll);
address.addEventListener('input', () => render(status.textContent));
step.addEventListener('click', () => render(executeOne()));
stop.addEventListener('click', () => { running = false; render('Stopped.'); });
run.addEventListener('click', () => {
  running = true;
  render('Running…');
  function batch() {
    if (!running) return;
    let message = '';
    for (let i = 0; i < 256 && running && ready && (cpu.pc() >>> 0) < length; i++) message = executeOne();
    if (running && ready && (cpu.pc() >>> 0) < length) return setTimeout(batch, 0);
    running = false;
    render(message);
  }
  setTimeout(batch, 0);
});

try {
  // Match the module's release version so cached WASM cannot outlive its JS.
  const wasmUrl = new URL('toy_cpu_web.wasm', import.meta.url);
  wasmUrl.search = new URL(import.meta.url).search;
  const response = await fetch(wasmUrl);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const wasm = await WebAssembly.instantiate(await response.arrayBuffer());
  cpu = wasm.instance.exports;
  loadProgram();
} catch (error) {
  status.textContent = `Could not load the CPU: ${error.message}. Build the WebAssembly file and serve this directory over HTTP.`;
}
