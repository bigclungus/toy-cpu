import { test } from 'node:test';
import assert from 'node:assert/strict';
import { programStorage } from './program-storage.js';

test('draft and four slots persist independently, including an empty program', () => {
  const map = new Map<string, string>();
  const storage: Pick<Storage, "getItem" | "setItem"> = { getItem: key => map.get(key) ?? null, setItem: (key, value) => map.set(key, value) };
  const a = programStorage(storage);
  a.saveDraft('working');
  for (let i = 1; i <= 4; i++) a.save(i, `program ${i}`);
  a.save(2, '');
  const b = programStorage(storage);
  assert.equal(b.draft(), 'working');
  assert.deepEqual([1, 2, 3, 4].map(i => b.read(i)), ['program 1', '', 'program 3', 'program 4']);
  assert.throws(() => b.save(5, 'extra'), RangeError);
  assert.throws(() => b.read(0), RangeError);
});
