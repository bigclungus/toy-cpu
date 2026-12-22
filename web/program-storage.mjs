// Four explicit local slots plus an automatically saved working draft.
const PREFIX = 'toy-cpu.program.';
export function programStorage(storage) {
  const key = slot => {
    if (!Number.isInteger(slot) || slot < 1 || slot > 4) throw new RangeError('slot must be 1 to 4');
    return PREFIX + slot;
  };
  return {
    draft: () => storage.getItem(PREFIX + 'draft'),
    saveDraft: text => storage.setItem(PREFIX + 'draft', text),
    read: slot => storage.getItem(key(slot)),
    save: (slot, text) => storage.setItem(key(slot), text),
  };
}
