// Only the Web Crypto operations needed for HS256 pre-request scripts.
const cryptoBytes = value => {
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  throw new TypeError('Expected a buffer or typed array');
};
const fromBinary = value => Uint8Array.from(value, char => char.charCodeAt(0));
const toBinary = value => {
  const bytes = cryptoBytes(value);
  if (bytes.length > 1024 * 1024) throw new RangeError('Crypto input exceeds 1 MiB');
  let output = '';
  for (let offset = 0; offset < bytes.length; offset += 8192) {
    output += String.fromCharCode(...bytes.subarray(offset, offset + 8192));
  }
  return output;
};
const cryptoOperation = (operation, value, key) => {
  const output = transformCrypto(operation, value, key);
  if (output === null) throw new RangeError('Crypto input exceeds limit');
  return output;
};
const TextEncoder = class TextEncoder {
  get encoding() { return 'utf-8'; }
  encode(value = '') { return fromBinary(cryptoOperation('utf8', String(value))); }
};
const btoa = value => {
  const binary = String(value);
  if (/[^\x00-\xff]/.test(binary)) throw new TypeError('Invalid binary string');
  return cryptoOperation('base64', binary);
};
const cryptoKeys = new WeakMap();
const algorithmName = algorithm => String(algorithm?.name ?? algorithm).toUpperCase();
const subtle = Object.freeze({
  async importKey(format, keyData, algorithm, extractable, usages) {
    if (format !== 'raw' || algorithmName(algorithm) !== 'HMAC'
        || algorithmName(algorithm.hash) !== 'SHA-256' || extractable
        || !Array.isArray(usages) || usages.length !== 1 || usages[0] !== 'sign') {
      throw new TypeError('Only non-extractable raw HMAC SHA-256 signing keys are supported');
    }
    const bytes = cryptoBytes(keyData);
    if (bytes.length === 0 || bytes.length > 64 * 1024) throw new RangeError('Invalid signing key length');
    const key = Object.freeze(Object.create(null));
    cryptoKeys.set(key, toBinary(bytes));
    return key;
  },
  async sign(algorithm, key, bytes) {
    if (algorithmName(algorithm) !== 'HMAC' || !cryptoKeys.has(key)) {
      throw new TypeError('An imported HMAC signing key is required');
    }
    return fromBinary(cryptoOperation('hmac', toBinary(bytes), cryptoKeys.get(key))).buffer;
  },
});
const crypto = Object.freeze({subtle});
