import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// Exercise the actual page handlers against a minimal DOM and the real WASM.
type PageEvent = Pick<Event, 'type' | 'preventDefault'> & { key?: string };
const tags: Record<string, string> = {
  program: 'textarea', address: 'input', 'program-slot': 'select',
  'save-slot': 'button', 'load-slot': 'button', load: 'button', step: 'button', run: 'button', stop: 'button',
};

class Element {
  value = '';
  textContent = '';
  attributes: Record<string, string> = {};
  listeners: Record<string, ((event: PageEvent) => void)[]> = {};
  children: Element[] = [];
  style = { setProperty() {} };
  classList = { toggle() {} };
  hidden = false;
  focused = false;
  checked = false;
  disabled = false;
  constructor(readonly id = '', readonly localName = tags[id] ?? 'div') {}
  addEventListener(type: string, fn: (event: PageEvent) => void) { (this.listeners[type] ??= []).push(fn); }
  dispatchEvent(event: PageEvent) { for (const fn of this.listeners[event.type] ?? []) fn(event); return true; }
  click() { this.dispatchEvent(new Event('click')); }
  setAttribute(name: string, value: string) { this.attributes[name] = String(value); }
  getAttribute(name: string) { return this.attributes[name]; }
  append(...items: Element[]) { this.children.push(...items); }
  replaceChildren(...items: Element[]) { this.children = items; }
  focus() { this.focused = true; }
}

const values = new Map<string, string>();
const localStorage: Pick<Storage, 'getItem' | 'setItem'> = {
  getItem: key => values.get(key) ?? null,
  setItem: (key, value) => values.set(key, String(value)),
};
let serial = 0;
async function page() {
  const elements = new Map<string, Element>();
  const get = (id: string) => {
    const element = elements.get(id) ?? new Element(id);
    elements.set(id, element);
    return element;
  };
  get('program').value = 'NOP'; get('program-slot').value = '1'; get('address').value = '0';
  const tabs = ['instructions', 'directives', 'terms'].map((name, i) => {
    const tab = get('tab-' + name); tab.setAttribute('aria-controls', 'panel-' + name); tab.setAttribute('aria-selected', String(i === 0)); get('panel-' + name).hidden = i !== 0; return tab;
  });
  Object.assign(globalThis, {
    document: {
      getElementById: get, querySelector: () => get('editor-shell'),
      querySelectorAll: () => tabs, createElement: (tag: string) => new Element('', tag),
    },
    window: { localStorage },
    confirm: () => true,
    fetch: async (url: URL) => new Response(await readFile(url)),
  });
  await import(`./app.js?instance=${serial++}`);
  assert.match(get('status').textContent, /^Loaded /);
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

test('HALT is shown in the inspector and stops Step and Run until reset', async () => {
  values.clear();
  const { get } = await page();
  get('program').value = 'MOVI A, 1\nHALT\nMOVI A, 99';
  get('program').dispatchEvent(new Event('input'));
  get('load').click();
  get('address').value = '1';
  get('address').dispatchEvent(new Event('input'));
  assert.equal(get('memory').textContent, 'Memory[1] = 31 (HALT)');
  get('step').click();
  get('step').click();
  assert.equal(get('status').textContent, 'Program halted. Load / reset to run again.');
  assert.equal(get('a').textContent, '1');
  assert.equal(get('pc').textContent, '1');
  assert.equal(get('step').disabled, true);
  assert.equal(get('run').disabled, true);
  get('load').click();
  assert.equal(get('step').disabled, false);
  get('run').click();
  await new Promise(resolve => setTimeout(resolve, 30));
  assert.equal(get('status').textContent, 'Program halted. Load / reset to run again.');
  assert.equal(get('a').textContent, '1');
  assert.equal(get('run').disabled, true);
});

test('device controls update from the running WASM session', async () => {
  values.clear();
  const { get } = await page();
  get('program').value = `@io:switch toggle, 100
@io:lamp light, 101
@io:textin keys, 102
@io:textout screen, 103, 2
MOVI A, toggle
LOAD B, A
MOVI C, light
STORE C, B
MOVI A, keys
LOAD B, A
MOVI C, screen
STORE C, B`;
  get('program').dispatchEvent(new Event('input'));
  get('load').click();
  const [toggle, light, keys, screen] = get('devices').children;
  const checkbox = toggle.children[1].children[0];
  checkbox.checked = true;
  checkbox.dispatchEvent(new Event('change'));
  const form = keys.children[1];
  form.children[0].value = 'Z';
  form.dispatchEvent(new Event('submit'));
  assert.equal(keys.children[2].textContent, 'One character waiting');
  for (let i = 0; i < 8; i++) get('step').click();
  assert.equal(light.children[1].getAttribute('aria-label'), 'light: on');
  assert.equal(keys.children[2].textContent, 'Ready');
  assert.equal(screen.children[1].textContent, 'Z ');
  assert.equal(get('status').textContent, 'Program finished.');
});
