// Preprocess source into positioned statements, resolve aliases, then encode words.
const ops = { NOP: 1, MOVI: 2, MOV: 3, ADD: 4, SUB: 5, LOAD: 6, STORE: 7, CMP: 8, JMP: 9, JE: 10, JNE: 11, AND: 12, OR: 13, XOR: 14, JO: 15, PUSH: 18, POP: 19, CALL: 20, RET: 21, MUL: 22, DIV: 23, SHL: 24, SHR: 25, ROL: 26, ROR: 27, ENABLEINT: 28, DISABLEINT: 29, IRET: 30 };
const registers = { A: 0, B: 1, C: 2, S: 3, PC: 4, SP: 5 };
const identifier = /^[a-z_][a-z0-9_]*$/i;

function numeric(text, max) {
  if (!/^(?:[0-9]+|0x[0-9a-f]+|0b[01]+)$/i.test(text)) throw new Error('expected an unsigned decimal, hexadecimal or binary number');
  const n = Number(text);
  if (!Number.isSafeInteger(n) || n > max) throw new Error(`number must be between 0 and ${max}`);
  return n;
}

// Quotes have no escapes. Commas and semicolons inside either quote are literal.
function tokenize(raw) {
  let quote = '', end = raw.length;
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i];
    if (quote) { if (c === quote) quote = ''; }
    else if (c === '"' || c === "'") quote = c;
    else if (c === ';') { end = i; break; }
  }
  if (quote) throw new Error('unterminated literal');
  return raw.slice(0, end).trim();
}
function argumentsOf(text) {
  if (!text) return [];
  const args = [];
  let quote = '', start = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) { if (c === quote) quote = ''; }
    else if (c === '"' || c === "'") quote = c;
    else if (c === ',') { args.push(text.slice(start, i).trim()); start = i + 1; }
  }
  args.push(text.slice(start).trim());
  if (args.some(arg => !arg)) throw new Error('empty argument');
  return args;
}
function literal(text, stringAllowed) {
  if (text.startsWith('"') || text.startsWith("'")) {
    const q = text[0];
    if (text.length < 2 || !text.endsWith(q) || text.slice(1, -1).includes(q)) throw new Error('invalid literal');
    const body = text.slice(1, -1);
    if (!body.length) throw new Error('empty literal');
    if (!/^[\x00-\x7f]+$/.test(body)) throw new Error('literals must be ASCII');
    if (q === "'" && body.length !== 1) throw new Error('character literal must contain exactly one ASCII character');
    if (q === '"' && !stringAllowed) throw new Error('string allowed only in @asm:data');
    return Array.from(body, c => c.charCodeAt(0));
  }
  return null;
}

export function assemble(source, encode, addresses = []) {
  const labels = new Map(), statements = [], devices = [], occupied = new Map();
  let cursor = 0, started = false, stackEnabled = false;
  const atLine = (index, action) => {
    try { return action(); } catch (e) { throw new Error(`Line ${index + 1}: ${e.message}.`); }
  };
  const define = (name, value, index) => {
    if (!identifier.test(name)) throw new Error('invalid label name');
    const key = name.toUpperCase();
    if (labels.has(key)) throw new Error(`duplicate label ${name}`);
    labels.set(key, { value, index, name });
  };
  // Pass 1: strip comments, expand data strings, lay out code and collect labels.
  for (const [index, raw] of source.split(/\r?\n/).entries()) atLine(index, () => {
    let line = tokenize(raw);
    const label = /^([a-z_][a-z0-9_]*):/i.exec(line);
    if (label) {
      started = true;
      if (cursor >= (stackEnabled ? 31744 : 32768)) throw new Error('label is outside available memory');
      define(label[1], cursor, index);
      line = line.slice(label[0].length).trim();
    }
    if (!line) return;
    if (line.startsWith('#')) {
      started = true;
      const target = numeric(line.slice(1), 32767);
      if (target < cursor) throw new Error('address directive cannot move backwards or overlap previous words');
      cursor = target;
      return;
    }
    const directive = /^@([a-z]+):([a-z]+)(?:\s+(.*))?$/i.exec(line);
    if (directive) {
      const type = `${directive[1]}:${directive[2]}`.toLowerCase();
      const args = argumentsOf(directive[3] || '');
      if (['io:lamp', 'io:switch', 'io:textout', 'io:textin'].includes(type)) {
        if (started) throw new Error('I/O declarations must appear before code, labels and assembler directives');
        const kind = type.slice(3);
        if (kind === 'textout' ? args.length !== 3 : kind === 'lamp' ? args.length !== 2 : ![2, 3].includes(args.length)) throw new Error('invalid I/O declaration arguments');
        if (!identifier.test(args[0])) throw new Error('invalid device name');
        if (!identifier.test(args[1])) numeric(args[1], 32767);
        const device = { kind, name: args[0], reference: args[1], widthRef: kind === 'textout' ? args[2] : null, handlerRef: kind !== 'textout' ? args[2] : null, index };
        define(device.name, device, index);
        devices.push(device);
        return;
      }
      if (type === 'asm:stack') {
        if (started || stackEnabled) throw new Error('@asm:stack must appear once after I/O declarations and before code, labels or other directives');
        if (args.length) throw new Error('@asm:stack takes no operands');
        stackEnabled = true;
        started = true;
        return;
      }
      started = true;
      if (type === 'asm:address') {
        if (args.length !== 1) throw new Error('@asm:address expects one numeric address');
        const target = numeric(args[0], 32767);
        if (target < cursor) throw new Error('address directive cannot move backwards or overlap previous words');
        cursor = target;
        return;
      }
      if (type !== 'asm:data') throw new Error(`unknown directive @${type}`);
      if (!args.length) throw new Error('@asm:data expects at least one value');
      const values = args.flatMap(arg => literal(arg, true) ?? [arg]);
      if (cursor + values.length > (stackEnabled ? 31744 : 32768)) throw new Error('program exceeds available memory or overlaps the stack');
      addresses[index] = { start: cursor, end: cursor + values.length - 1 };
      statements.push({ index, cursor, type: 'data', values });
      for (let i = 0; i < values.length; i++) occupied.set(cursor + i, index);
      cursor += values.length;
      return;
    }
    started = true;
    const match = /^([a-z]+)(?:\s+(.*))?$/i.exec(line);
    if (!match) throw new Error('invalid syntax');
    if (cursor >= (stackEnabled ? 31744 : 32768)) throw new Error('program exceeds available memory or overlaps the stack');
    addresses[index] = { start: cursor, end: cursor };
    statements.push({ index, cursor, type: 'instruction', op: match[1].toUpperCase(), args: argumentsOf(match[2] || '') });
    occupied.set(cursor, index);
    cursor++;
  });

  // Pass 2: resolve label and device aliases, detecting dependency cycles.
  function resolve(text, max, visiting = new Set()) {
    if (!identifier.test(text)) return numeric(text, max);
    const key = text.toUpperCase(), entry = labels.get(key);
    if (!entry) throw new Error(`unknown label ${text}`);
    if (visiting.has(key)) throw new Error(`cyclic device address involving ${text}`);
    visiting.add(key);
    const n = typeof entry.value === 'number' ? entry.value : resolve(entry.value.reference, 32767, visiting);
    visiting.delete(key);
    if (n > max) throw new Error(`number must be between 0 and ${max}`);
    return n;
  }
  const mapped = new Set();
  for (const device of devices) atLine(device.index, () => {
    device.address = resolve(device.name, 32767);
    device.width = device.widthRef ? numeric(device.widthRef, 32768) : 1;
    if (!device.width || device.address + device.width > 32768) throw new Error('device range outside memory');
    if (device.handlerRef) {
      if (!stackEnabled) throw new Error('interrupt handlers require @asm:stack');
      device.handler = resolve(device.handlerRef, 32767);
    }
    for (let address = device.address; address < device.address + device.width; address++) {
      if (stackEnabled && address >= 31744) throw new Error(`device address ${address} overlaps the stack`);
      if (mapped.has(address)) throw new Error(`duplicate device address ${address}`);
      if (occupied.has(address)) throw new Error(`device address ${address} overlaps code or data on line ${occupied.get(address) + 1}`);
      mapped.add(address);
    }
  });
  for (const device of devices) atLine(device.index, () => {
    if (device.handler !== undefined && (device.handler >= cursor || mapped.has(device.handler))) throw new Error('interrupt handler must be in loaded memory and not on a device');
  });
  const value = (text, max) => {
    if (typeof text === 'number') return text;
    const char = literal(text, false);
    return char ? char[0] : resolve(text, max);
  };
  const reg = text => {
    const name = text?.toUpperCase();
    if (!Object.hasOwn(registers, name)) throw new Error('expected register S, A, B, C, PC or SP');
    return registers[name];
  };
  // Pass 3: encode the resolved, desugared statements.
  const words = [];
  for (const stmt of statements) atLine(stmt.index, () => {
    while (words.length < stmt.cursor) words.push(0);
    if (stmt.type === 'data') {
      for (const item of stmt.values) words.push(value(item, 0xffffffff));
      return;
    }
    const { op, args } = stmt;
    let dst = 0, operand = 0;
    if (['NOP', 'RET', 'ENABLEINT', 'DISABLEINT', 'IRET'].includes(op)) {
      if (args.length !== 0) throw new Error(`${op} takes no operands`);
    } else if (op === 'PUSH' || op === 'POP') {
      if (args.length !== 1) throw new Error(`${op} expects one register`);
      dst = reg(args[0]);
    } else if (['JMP', 'JE', 'JNE', 'JO', 'CALL'].includes(op)) {
      if (args.length !== 1) throw new Error(`${op} expects one address`);
      operand = value(args[0], 32767);
    } else if (Object.hasOwn(ops, op)) {
      if (args.length !== 2) throw new Error(`${op} expects two comma-separated operands`);
      dst = reg(args[0]);
      operand = op === 'MOVI' ? value(args[1], 0x3fffff) : reg(args[1]);
    } else throw new Error(`unknown instruction ${op}`);
    const word = encode(ops[op], dst, operand) >>> 0;
    if (!word) throw new Error(`invalid operands for ${op}`);
    words.push(word);
  });
  return { words, devices: devices.map(({kind, name, address, width, handler}) => ({kind, name, address, ...(kind === 'textout' ? {width} : {}), ...(handler !== undefined ? {handler} : {})})), stackEnabled };
}
