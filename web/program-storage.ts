// Four explicit local slots plus an automatically saved working draft.
const PREFIX = 'toy-cpu.program.';
export function programStorage(storage: Pick<Storage, 'getItem' | 'setItem'>) {
  const key = (slot: number) => {
    if (!Number.isInteger(slot) || slot < 1 || slot > 4) throw new RangeError('slot must be 1 to 4');
    return PREFIX + slot;
  };
  return {
    draft: () => storage.getItem(PREFIX + 'draft'),
    saveDraft: (text: string) => storage.setItem(PREFIX + 'draft', text),
    read: (slot: number) => storage.getItem(key(slot)),
    save: (slot: number, text: string) => storage.setItem(key(slot), text),
  };
}
