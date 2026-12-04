// Independent compatibility adapter. Not the Postman sandbox implementation.
// All pm objects and functions exposed to scripts are created inside the VM.
'use strict';
const vm = require('node:vm');
const {createHmac} = require('node:crypto');

// Accept and return primitives only. A host object must never reach script code.
function transformCrypto(operation, value, key) {
  if (typeof value !== 'string' || value.length > 1024 * 1024) return null;
  try {
    switch (operation) {
      case 'utf8': return Buffer.from(value, 'utf8').toString('latin1');
      case 'base64': return Buffer.from(value, 'latin1').toString('base64');
      case 'hmac':
        if (typeof key !== 'string' || key.length > 64 * 1024) return null;
        return createHmac('sha256', Buffer.from(key, 'latin1')).update(value, 'latin1').digest('latin1');
      default: return null;
    }
  } catch {
    return null;
  }
}

let input = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', chunk => {
  input += chunk;
  if (input.length > 16 * 1024 * 1024) process.exit(2);
});
process.stdin.on('end', () => {
  try {
    const [adapter, source, data] = JSON.parse(input);
    const context = vm.createContext(Object.create(null), {
      codeGeneration: {strings: false, wasm: false},
      microtaskMode: 'afterEvaluate',
    });
    const compile = (body, params) => vm.compileFunction(
      `"use strict"; return (async () => {\n${body}\n})();`, params, {parsingContext: context},
    );
    const execute = compile(source, ['pm', 'console', 'TextEncoder', 'btoa', 'crypto']);
    const setup = compile(adapter, ['execute', 'transformCrypto', 'dataJson']);
    context.start = () => setup(execute, transformCrypto, data);
    // Remove the host callback before scripts start. All supported async APIs
    // settle in the VM's own microtask queue, inside the execution timeout.
    const readResult = new vm.Script(`(() => {
      const start = globalThis.start;
      delete globalThis.start;
      const apply = Reflect.apply;
      const then = Promise.prototype.then;
      let result = 4;
      apply(then, start(), [value => { result = value; }, error => {
        result = error?.message === 'CODISSEU_NO_ENVIRONMENT' ? 5
          : error?.message === 'CODISSEU_UNDEFINED_VARIABLE' ? 6 : 4;
      }]);
      return () => result;
    })()`).runInContext(context, {timeout: 1000, breakOnSigint: true});
    const result = readResult();
    if (typeof result === 'number') process.exit(result);
    if (typeof result !== 'string' || Buffer.byteLength(result) > 1024 * 1024) process.exit(3);
    process.stdout.write(result);
  } catch {
    // Only fixed adapter codes cross the boundary; never echo arbitrary errors.
    process.exitCode = 4;
  }
});
