import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// Exercise the actual page handlers against a minimal DOM and the real WASM.
class Element {
  constructor(id = '') { this.id = id; this.value = ''; this.textContent = ''; this.attributes = {}; this.listeners = {}; this.children = []; this.style = { setProperty() {} }; this.classList = { toggle() {} }; this.hidden = false; }
  addEventListener(type, fn) { (this.listeners[type] ??= []).push(fn); }
  dispatchEvent(event) { for (const fn of this.listeners[event.type] ?? []) fn(event); return true; }
  click() { this.dispatchEvent({ type: 'click', preventDefault() {} }); }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  getAttribute(name) { return this.attributes[name]; }
  append(...items) { this.children.push(...items); }
  replaceChildren(...items) { this.children = items; }
  focus() { this.focused = true; }
}

const values = new Map();
const localStorage = { getItem: key => values.has(key) ? values.get(key) : null, setItem: (key, value) => values.set(key, String(value)) };
let serial = 0;
async function page() {
  const elements = new Map();
  const get = id => { if (!elements.has(id)) elements.set(id, new Element(id)); return elements.get(id); };
  get('program').value = 'NOP'; get('program-slot').value = '1'; get('address').value = '0';
  const tabs = ['instructions', 'directives', 'terms'].map((name, i) => {
    const tab = get('tab-' + name); tab.setAttribute('aria-controls', 'panel-' + name); tab.setAttribute('aria-selected', String(i === 0)); get('panel-' + name).hidden = i !== 0; return tab;
  });
  globalThis.document = { getElementById: get, querySelector: () => get('editor-shell'), querySelectorAll: () => tabs, createElement: () => new Element() };
  globalThis.window = { localStorage };
  globalThis.confirm = () => true;
  globalThis.fetch = async () => ({ ok: true, arrayBuffer: () => readFile(new URL('./target/wasm32-unknown-unknown/release/toy_cpu_web.wasm', import.meta.url)) });
  let source = await readFile(new URL('./app.js', import.meta.url), 'utf8');
  source = source.replace("'./assembler.mjs?v=20261222-interrupts'", JSON.stringify(new URL('./assembler.mjs', import.meta.url).href));
  source = source.replace("'./program-storage.mjs?v=20261222-interrupts'", JSON.stringify(new URL('./program-storage.mjs', import.meta.url).href));
  source = source.replace("new URL('toy_cpu_web.wasm', import.meta.url)", "new URL('http://localhost/toy_cpu_web.wasm')");
  await import('data:text/javascript;base64,' + Buffer.from(source + `\n// instance ${serial++}`).toString('base64'));
  return { get, tabs };
}

test('working draft and four slots persist through a page reload, with accessible reference tabs', async () => {
  values.clear();
  let { get, tabs } = await page();
  for (let i = 1; i <= 4; i++) {
    get('program-slot').value = String(i);
    get('program').value = `MOVI A, ${i}`;
    get('program').dispatchEvent(new Event('input'));
    get('save-slot').click();
    assert.equal(get('storage-status').textContent, `Saved to slot ${i}.`);
  }
  ({ get, tabs } = await page());
  assert.equal(get('program').value, 'MOVI A, 4');
  for (let i = 1; i <= 4; i++) {
    get('program-slot').value = String(i); get('load-slot').click();
    assert.equal(get('program').value, `MOVI A, ${i}`);
  }
  tabs[1].click();
  assert.equal(tabs[1].getAttribute('aria-selected'), 'true');
  assert.equal(get('panel-directives').hidden, false);
  assert.equal(get('panel-instructions').hidden, true);
  tabs[1].dispatchEvent({ type: 'keydown', key: 'ArrowRight', preventDefault() {} });
  assert.equal(tabs[2].getAttribute('aria-selected'), 'true');
  assert.equal(get('panel-terms').hidden, false);
  assert.equal(get('panel-directives').hidden, true);
  assert.equal(tabs[2].focused, true);
});
