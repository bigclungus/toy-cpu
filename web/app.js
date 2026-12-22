import { assemble } from './assembler.mjs?v=20261222-math';

const $ = id => document.getElementById(id);
const editor = $('program');
const status = $('status');
const load = $('load');
const step = $('step');
const run = $('run');
const stop = $('stop');
const address = $('address');
let cpu;
let length = 0;
let ready = false;
let running = false;
let loaded = false;
let lineAddresses = [];
let devices = [];
let deviceRows = [];
const gutter = $('gutter');
const highlights = $('highlights');

function updateLines() {
  const current = loaded && cpu ? cpu.pc() >>> 0 : null;
  const rows = editor.value.split(/\r?\n/);
  const width = lineAddresses.reduce((max, range) => Math.max(max, range.start === range.end ? String(range.start).length : `${range.start}–${range.end}`.length), 5);
  document.querySelector('.editor-shell').style.setProperty('--gutter-width', `calc(${width}ch + 0.5rem)`);
  gutter.replaceChildren();
  highlights.replaceChildren();
  for (let i = 0; i < rows.length; i++) {
    const range = lineAddresses[i];
    const active = current !== null && range !== undefined && current >= range.start && current <= range.end;
    const number = document.createElement('div');
    number.textContent = range === undefined ? '' : range.start === range.end ? `${range.start}` : `${range.start}–${range.end}`;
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
  if (opcode === 21) return 'RET';
  if (opcode === 20) return `CALL ${word >>> 8}`;
  const names = ['A', 'B', 'C', 'S', 'PC', 'SP'];
  if (opcode === 18 || opcode === 19) return `${opcode === 18 ? 'PUSH' : 'POP'} ${names[(word >>> 8) & 7]}`;
  if (opcode === 16 || opcode === 17) return `MOVI ${opcode === 16 ? 'PC' : 'SP'}, ${word >>> 10}`;
  const dst = names[((word >>> 8) & 3) | (opcode === 2 ? 0 : (((word >>> 12) & 1) << 2))];
  const operand = opcode === 2 ? word >>> 10 : names[((word >>> 10) & 3) | (((word >>> 13) & 1) << 2)];
  return `${({3:'MOV', 4:'ADD', 5:'SUB', 6:'LOAD', 7:'STORE', 8:'CMP', 12:'AND', 13:'OR', 14:'XOR', 22:'MUL', 23:'DIV', 24:'SHL', 25:'SHR', 26:'ROL', 27:'ROR'})[opcode] ?? 'MOVI'} ${dst}, ${operand}`;
}

function render(message) {
  for (const name of ['s', 'a', 'b', 'c', 'sp']) $(name).textContent = cpu[`register_${name}`]() >>> 0;
  $('pc').textContent = cpu.pc() >>> 0;
  const addr = address.value;
  const n = Number(addr);
  if (addr !== '' && Number.isInteger(n) && n >= 0 && n < 32768) {
    const device = devices.find(d => d.address === n);
    if (device) {
      const state = cpu.device_state(n);
      $('memory').textContent = `${device.kind} ${device.name} at ${n}: ${state ? 'on' : 'off'} (${device.kind === 'lamp' ? 'write-only' : 'read-only'})`;
    } else {
      const word = cpu.memory_read(n) >>> 0;
      $('memory').textContent = `Memory[${n}] = ${word} (${disassemble(word)})`;
    }
  } else {
    $('memory').textContent = 'Enter a valid word address (0 to 32767).';
  }
  for (const { device, control } of deviceRows) {
    const on = cpu.device_state(device.address) === 1;
    if (device.kind === 'lamp') {
      control.textContent = on ? 'On' : 'Off';
      control.classList.toggle('on', on);
    } else control.checked = on;
  }
  status.textContent = message;
  updateLines();
  load.disabled = running;
  step.disabled = run.disabled = !ready || running || (cpu.pc() >>> 0) >= length;
  stop.disabled = !running;
  editor.disabled = running;
}

function buildDevices() {
  const container = $('devices');
  container.replaceChildren();
  deviceRows = [];
  if (!devices.length) {
    container.textContent = 'No I/O devices declared.';
    return;
  }
  for (const device of devices) {
    const row = document.createElement('div');
    row.className = 'device';
    const label = document.createElement('label');
    label.textContent = `${device.name} (${device.kind}, ${device.address}) `;
    const control = document.createElement(device.kind === 'lamp' ? 'output' : 'input');
    if (device.kind === 'lamp') control.className = 'lamp';
    else {
      control.type = 'checkbox';
      control.addEventListener('change', () => {
        cpu.device_set_switch(device.address, Number(control.checked));
        render(status.textContent);
      });
    }
    label.append(control);
    row.append(label);
    container.append(row);
    deviceRows.push({ device, control });
  }
}

function loadProgram() {
  try {
    const addresses = [];
    const assembled = assemble(editor.value, cpu.encode, addresses);
    const { words } = assembled;
    lineAddresses = addresses;
    cpu.reset();
    if (assembled.stackEnabled && !cpu.enable_stack()) throw new Error('Could not enable stack.');
    for (const word of words) {
      if (!cpu.append(word)) throw new Error('Could not load program into memory.');
    }
    for (const device of assembled.devices) {
      if (!cpu.device_add(device.address, device.kind === 'lamp' ? 1 : 2)) throw new Error('Could not map I/O device.');
    }
    devices = assembled.devices;
    buildDevices();
    length = words.length;
    ready = true;
    loaded = true;
    render(length ? `Loaded ${length} word(s).` : 'Program is empty.');
  } catch (error) {
    ready = false;
    loaded = false;
    devices = [];
    buildDevices();
    render(error.message);
  }
}

function executeOne() {
  const result = cpu.step();
  if (result === 2) { ready = false; return 'Invalid instruction in memory.'; }
  if (result === 3) { ready = false; return 'Memory access fault (out of range or invalid device access).'; }
  if (result === 4) { running = false; return 'Arithmetic overflow or underflow. S bit 1 set; step or run to resume.'; }
  if (result === 10) { ready = false; return 'Division by zero. CPU state unchanged.'; }
  const stackErrors = { 5: 'Stack is not enabled.', 6: 'Stack overflow.', 7: 'Stack underflow.', 8: 'Invalid stack pointer.', 9: 'Invalid return address.' };
  if (stackErrors[result]) { ready = false; return stackErrors[result]; }
  if (result === 0 || (cpu.pc() >>> 0) >= length) return 'Program finished.';
  return 'Stepped one instruction.';
}

load.addEventListener('click', loadProgram);
editor.addEventListener('input', () => {
  ready = false;
  loaded = false;
  lineAddresses = [];
  devices = [];
  buildDevices();
  try { assemble(editor.value, cpu.encode, lineAddresses); } catch (_) { /* Keep addresses through the last valid line. */ }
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
    if (running && ready && (cpu.pc() >>> 0) < length) { render('Running…'); return setTimeout(batch, 0); }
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
