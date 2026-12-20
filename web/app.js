const $ = id => document.getElementById(id);
const editor = $('program');
const status = $('status');
const load = $('load');
const step = $('step');
const run = $('run');
let cpu;
let length = 0;
let ready = false;
let running = false;

function render(message) {
  for (const name of ['a', 'b', 'c']) $(name).textContent = cpu[`register_${name}`]() >>> 0;
  $('pc').textContent = cpu.pc() >>> 0;
  status.textContent = message;
  load.disabled = running;
  step.disabled = run.disabled = !ready || running || (cpu.pc() >>> 0) >= length;
  editor.disabled = running;
}

function parse(source) {
  const instructions = [];
  for (const [index, raw] of source.split(/\r?\n/).entries()) {
    const line = raw.split(';', 1)[0].trim();
    if (!line) continue;
    if (line.toUpperCase() !== 'NOP') throw new Error(`Line ${index + 1}: unknown instruction "${line}". Only NOP is supported.`);
    instructions.push(1);
    if (instructions.length > 32768) throw new Error('Program exceeds memory (32768 words).');
  }
  return instructions;
}

function loadProgram() {
  try {
    const instructions = parse(editor.value);
    cpu.reset();
    for (const opcode of instructions) {
      if (!cpu.append(opcode)) throw new Error('Could not load program into memory.');
    }
    length = instructions.length;
    ready = true;
    render(length ? `Loaded ${length} instruction(s).` : 'Program is empty.');
  } catch (error) {
    ready = false;
    render(error.message);
  }
}

function executeOne() {
  const result = cpu.step();
  if (result === 2) { ready = false; return 'Invalid instruction in memory.'; }
  if (result === 0 || (cpu.pc() >>> 0) >= length) return 'Program finished.';
  return 'Stepped one instruction.';
}

load.addEventListener('click', loadProgram);
editor.addEventListener('input', () => { ready = false; render('Program changed. Load it before executing.'); });
step.addEventListener('click', () => render(executeOne()));
run.addEventListener('click', () => {
  running = true;
  render('Running…');
  function batch() {
    let message = '';
    for (let i = 0; i < 256 && ready && (cpu.pc() >>> 0) < length; i++) message = executeOne();
    if (ready && (cpu.pc() >>> 0) < length) return setTimeout(batch, 0);
    running = false;
    render(message);
  }
  setTimeout(batch, 0);
});

try {
  const response = await fetch('toy_cpu_web.wasm');
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const wasm = await WebAssembly.instantiate(await response.arrayBuffer());
  cpu = wasm.instance.exports;
  loadProgram();
} catch (error) {
  status.textContent = `Could not load the CPU: ${error.message}. Build the WebAssembly file and serve this directory over HTTP.`;
}
