import { assemble, type Device, type LineAddresses } from './assembler.js';
import { programStorage } from './program-storage.js';
import { instantiateCpu, type Cpu } from './cpu.js';

function $(id: string): HTMLElement {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing #${id}`);
  return element;
}

function field<K extends keyof HTMLElementTagNameMap>(id: string, tag: K): HTMLElementTagNameMap[K] {
  const element = $(id);
  if (element.localName !== tag) throw new Error(`Expected ${tag} for #${id}`);
  return element as HTMLElementTagNameMap[K];
}

const editor = field('program', 'textarea');
const slotSelect = field('program-slot', 'select');
const saveSlot = field('save-slot', 'button');
const loadSlot = field('load-slot', 'button');
loadSlot.disabled = true; // Opening a slot triggers assembly, which needs the WASM encoder.
const status = $('status');
const load = field('load', 'button');
const step = field('step', 'button');
const run = field('run', 'button');
const stop = field('stop', 'button');
const address = field('address', 'input');
let cpu: Cpu;
let length = 0;
let ready = false;
let running = false;
let loaded = false;
let lineAddresses: LineAddresses = [];
let devices: Device[] = [];
let refreshDevices: Array<() => void> = [];
const editorShell = document.querySelector<HTMLElement>('.editor-shell');
if (!editorShell) throw new Error('Missing editor shell');
const editorStyle = editorShell.style;
const gutter = $('gutter');
const highlights = $('highlights');

function updateLines() {
  const current = loaded && cpu ? cpu.pc() >>> 0 : null;
  const rows = editor.value.split(/\r?\n/);
  const width = lineAddresses.reduce((max, range) => !range ? max : Math.max(max, range.start === range.end ? String(range.start).length : `${range.start}–${range.end}`.length), 5);
  editorStyle.setProperty('--gutter-width', `calc(${width}ch + 0.5rem)`);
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

function disassemble(word: number) {
  if (!cpu.valid_instruction(word)) return 'Invalid instruction';
  const opcode = word & 0xff;
  if (opcode === 1) return 'NOP';
  if (opcode === 31) return 'HALT';
  if (opcode === 15) return `JO ${word >>> 8}`;
  if (opcode >= 9 && opcode <= 11) return `${['JMP', 'JE', 'JNE'][opcode - 9]} ${word >>> 8}`;
  if (opcode === 21) return 'RET';
  if (opcode >= 28 && opcode <= 30) return ['ENABLEINT', 'DISABLEINT', 'IRET'][opcode - 28];
  if (opcode === 20) return `CALL ${word >>> 8}`;
  const names = ['A', 'B', 'C', 'S', 'PC', 'SP'];
  if (opcode === 18 || opcode === 19) return `${opcode === 18 ? 'PUSH' : 'POP'} ${names[(word >>> 8) & 7]}`;
  if (opcode === 16 || opcode === 17) return `MOVI ${opcode === 16 ? 'PC' : 'SP'}, ${word >>> 10}`;
  const dst = names[((word >>> 8) & 3) | (opcode === 2 ? 0 : (((word >>> 12) & 1) << 2))];
  const operand = opcode === 2 ? word >>> 10 : names[((word >>> 10) & 3) | (((word >>> 13) & 1) << 2)];
  const namesByOpcode: Record<number, string> = {3:'MOV', 4:'ADD', 5:'SUB', 6:'LOAD', 7:'STORE', 8:'CMP', 12:'AND', 13:'OR', 14:'XOR', 22:'MUL', 23:'DIV', 24:'SHL', 25:'SHR', 26:'ROL', 27:'ROR'};
  return `${namesByOpcode[opcode] ?? 'MOVI'} ${dst}, ${operand}`;
}

function render(message: string) {
  for (const name of ['s', 'a', 'b', 'c', 'sp'] as const) $(name).textContent = String(cpu[`register_${name}`]() >>> 0);
  $('pc').textContent = String(cpu.pc() >>> 0);
  const addr = address.value;
  const n = Number(addr);
  if (addr !== '' && Number.isInteger(n) && n >= 0 && n < 32768) {
    const device = devices.find(d => n >= d.address && n < d.address + (d.width || 1));
    if (device) {
      if (device.kind === 'lamp' || device.kind === 'switch') {
        const state = cpu.device_state(n);
        $('memory').textContent = `${device.kind} ${device.name} at ${n}: ${state ? 'on' : 'off'} (${device.kind === 'lamp' ? 'write-only' : 'read-only'})`;
      } else {
        $('memory').textContent = `${device.kind} ${device.name} at ${n} (${device.kind === 'textout' ? 'write-only cell ' + (n - device.address) : 'read-only; inspection does not consume input'})`;
      }
    } else {
      const word = cpu.memory_read(n) >>> 0;
      $('memory').textContent = `Memory[${n}] = ${word} (${disassemble(word)})`;
    }
  } else {
    $('memory').textContent = 'Enter a valid word address (0 to 32767).';
  }
  for (const refresh of refreshDevices) refresh();
  status.textContent = message;
  updateLines();
  load.disabled = running;
  saveSlot.disabled = loadSlot.disabled = slotSelect.disabled = running;
  step.disabled = run.disabled = !ready || running || (cpu.pc() >>> 0) >= length;
  stop.disabled = !running;
  editor.disabled = running;
}

function buildDevices() {
  const container = $('devices');
  container.replaceChildren();
  refreshDevices = [];
  if (!devices.length) {
    container.textContent = 'No I/O devices declared.';
    return;
  }
  for (const device of devices) {
    const row = document.createElement('div');
    row.className = `device device-${device.kind}`;
    const label = document.createElement('div');
    label.className = 'device-label';
    label.textContent = `${device.name} · ${device.kind} · ${device.address}`;
    row.append(label);
    if (device.kind === 'lamp') {
      const control = document.createElement('output');
      control.className = 'indicator';
      row.append(control);
      refreshDevices.push(() => {
        const on = cpu.device_state(device.address) === 1;
        control.setAttribute('aria-label', `${device.name}: ${on ? 'on' : 'off'}`);
        control.classList.toggle('on', on);
      });
    } else if (device.kind === 'switch') {
      const housing = document.createElement('label');
      housing.className = 'toggle-housing';
      const control = document.createElement('input');
      control.type = 'checkbox';
      control.setAttribute('aria-label', `${device.name} switch`);
      const lever = document.createElement('span');
      lever.className = 'toggle-lever';
      lever.setAttribute('aria-hidden', 'true');
      control.addEventListener('change', () => {
        cpu.device_set_switch(device.address, Number(control.checked));
        render(status.textContent);
      });
      housing.append(control, lever);
      row.append(housing);
      refreshDevices.push(() => {
        control.checked = cpu.device_state(device.address) === 1;
      });
    } else if (device.kind === 'textout') {
      const display = document.createElement('pre');
      display.className = 'crt-screen crt-output';
      display.setAttribute('aria-label', `${device.name} text output`);
      const notice = document.createElement('div');
      notice.className = 'device-notice';
      row.append(display, notice);
      refreshDevices.push(() => {
        let text = '';
        for (let i = 0; i < device.width; i++) text += String.fromCharCode(cpu.text_byte(device.address + i, 0) || 32);
        if (display.textContent !== text) display.textContent = text;
      });
    } else {
      const form = document.createElement('form');
      form.className = 'crt-input';
      const control = document.createElement('input');
      control.type = 'text';
      control.className = 'crt-screen';
      control.autocomplete = 'off';
      control.maxLength = 1;
      control.setAttribute('aria-label', `${device.name} input character`);
      const send = document.createElement('button');
      send.type = 'submit';
      send.textContent = 'Send character (empty = Enter)';
      const display = document.createElement('div');
      display.className = 'device-notice';
      const notice = document.createElement('div');
      notice.className = 'device-notice';
      notice.setAttribute('role', 'status');
      form.addEventListener('submit', event => {
        event.preventDefault();
        const char = control.value;
        if (char && !/^[\x20-\x7e]$/.test(char)) { notice.textContent = 'One printable ASCII character only.'; return; }
        cpu.text_stage_clear();
        cpu.text_stage_push(char ? char.charCodeAt(0) : 10);
        const accepted = cpu.text_submit(device.address);
        control.value = '';
        notice.textContent = accepted ? '' : 'Character dropped: input occupied.';
        render(status.textContent);
      });
      form.append(control, send);
      row.append(form, display, notice);
      refreshDevices.push(() => {
        display.textContent = cpu.text_length(device.address) ? 'One character waiting' : 'Ready';
      });
    }
    container.append(row);
  }
}

function loadProgram() {
  try {
    const addresses: LineAddresses = [];
    const assembled = assemble(editor.value, cpu.encode, addresses);
    const { words } = assembled;
    lineAddresses = addresses;
    cpu.reset();
    if (assembled.stackEnabled && !cpu.enable_stack()) throw new Error('Could not enable stack.');
    for (const word of words) {
      if (!cpu.append(word)) throw new Error('Could not load program into memory.');
    }
    for (const device of assembled.devices) {
      for (let i = 0; i < (device.width || 1); i++) {
        if (!cpu.device_add(device.address + i, {lamp: 1, switch: 2, textout: 3, textin: 4}[device.kind])) throw new Error('Could not map I/O device.');
      }
      if (device.handler !== undefined && !cpu.device_handler(device.address, device.handler)) throw new Error('Could not configure interrupt handler.');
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
    render(error instanceof Error ? error.message : String(error));
  }
}

function executeOne() {
  const result = cpu.step();
  if (result === 12) { ready = false; return 'Program halted. Load / reset to run again.'; }
  if (result === 2) { ready = false; return 'Invalid instruction in memory.'; }
  if (result === 3) { ready = false; return 'Memory access fault (out of range or invalid device access).'; }
  if (result === 4) { running = false; return 'Arithmetic overflow or underflow. S bit 1 set; step or run to resume.'; }
  if (result === 10) { ready = false; return 'Division by zero. CPU state unchanged.'; }
  if (result === 11) { ready = false; return 'IRET outside an interrupt handler.'; }
  const stackErrors: Partial<Record<number, string>> = { 5: 'Stack is not enabled.', 6: 'Stack overflow.', 7: 'Stack underflow.', 8: 'Invalid stack pointer.', 9: 'Invalid return address.' };
  if (stackErrors[result]) { ready = false; return stackErrors[result]; }
  if (result === 0 || (cpu.pc() >>> 0) >= length) return 'Program finished.';
  return 'Stepped one instruction.';
}

let storage: ReturnType<typeof programStorage> | undefined;
try {
  storage = programStorage(window.localStorage);
  const draft = storage.draft();
  if (draft !== null) editor.value = draft;
} catch (_) { $('storage-status').textContent = 'Browser storage is unavailable.'; }
saveSlot.addEventListener('click', () => {
  try {
    if (!storage) throw new Error();
    const slot = Number(slotSelect.value);
    const old = storage.read(slot);
    if (old !== null && old !== editor.value && !confirm(`Overwrite program slot ${slot}?`)) return;
    storage.save(slot, editor.value);
    $('storage-status').textContent = `Saved to slot ${slot}.`;
  } catch (_) { $('storage-status').textContent = 'Could not save to browser storage.'; }
});
loadSlot.addEventListener('click', () => {
  try {
    if (!storage) throw new Error();
    const slot = Number(slotSelect.value), text = storage.read(slot);
    if (text === null) { $('storage-status').textContent = `Slot ${slot} is empty.`; return; }
    if (text !== editor.value && !confirm(`Replace the working program with slot ${slot}?`)) return;
    editor.value = text;
    editor.dispatchEvent(new Event('input'));
    $('storage-status').textContent = `Opened slot ${slot}. Load / reset to execute.`;
  } catch (_) { $('storage-status').textContent = 'Could not read browser storage.'; }
});
const tabs = [...document.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
function selectTab(tab: HTMLButtonElement) {
  for (const item of tabs) {
    const selected = item === tab;
    item.setAttribute('aria-selected', String(selected));
    item.tabIndex = selected ? 0 : -1;
    const panel = item.getAttribute('aria-controls');
    if (!panel) throw new Error('Reference tab missing aria-controls');
    $(panel).hidden = !selected;
  }
}
for (const tab of tabs) {
  tab.addEventListener('click', () => selectTab(tab));
  tab.addEventListener('keydown', event => {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const index = tabs.indexOf(tab);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
    selectTab(tabs[next]); tabs[next].focus();
  });
}

load.addEventListener('click', loadProgram);
editor.addEventListener('input', () => {
  try { storage?.saveDraft(editor.value); $('storage-status').textContent = ''; } catch (_) { $('storage-status').textContent = 'Could not save draft in browser storage.'; }
  ready = false;
  loaded = false;
  lineAddresses = [];
  devices = [];
  buildDevices();
  try { assemble(editor.value, cpu.encode, lineAddresses); } catch (_) { /* Keep addresses through the last valid line. */ }
  render('Program changed. Load it before executing.');
});
editor.addEventListener('scroll', syncScroll);
address.addEventListener('input', () => { if (cpu) render(status.textContent); });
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
  cpu = await instantiateCpu(await response.arrayBuffer());
  loadProgram();
} catch (error) {
  status.textContent = `Could not load the CPU: ${error instanceof Error ? error.message : String(error)}. Build the WebAssembly file and serve this directory over HTTP.`;
}
