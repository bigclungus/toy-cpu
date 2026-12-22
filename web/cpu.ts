// Exports from web/src/lib.rs. WebAssembly i32 results are signed JS numbers.
export interface Cpu {
  encode(op: number, dst: number, operand: number): number;
  valid_instruction(word: number): number;
  reset(): void;
  enable_stack(): number;
  append(word: number): number;
  step(): number;
  register_s(): number;
  register_a(): number;
  register_b(): number;
  register_c(): number;
  register_sp(): number;
  pc(): number;
  memory_read(address: number): number;
  device_add(address: number, kind: number): number;
  device_handler(address: number, handler: number): number;
  device_set_switch(address: number, value: number): number;
  device_state(address: number): number;
  text_stage_clear(): void;
  text_stage_push(byte: number): number;
  text_submit(address: number): number;
  text_length(address: number): number;
  text_byte(address: number, index: number): number;
}

const arities: { [K in keyof Cpu]: Parameters<Cpu[K]>['length'] } = {
  encode: 3, valid_instruction: 1, reset: 0, enable_stack: 0, append: 1, step: 0,
  register_s: 0, register_a: 0, register_b: 0, register_c: 0, register_sp: 0, pc: 0,
  memory_read: 1, device_add: 2, device_handler: 2, device_set_switch: 2, device_state: 1,
  text_stage_clear: 0, text_stage_push: 1, text_submit: 1, text_length: 1, text_byte: 2,
};

export async function instantiateCpu(bytes: BufferSource): Promise<Cpu> {
  const { instance } = await WebAssembly.instantiate(bytes);
  for (const [name, count] of Object.entries(arities)) {
    const fn = instance.exports[name];
    if (typeof fn !== 'function' || fn.length !== count) {
      throw new Error(`Incompatible CPU module, expected ${name} with ${count} arguments`);
    }
  }
  return instance.exports as WebAssembly.Exports & Cpu;
}
