import { createCipheriv, createDecipheriv, hkdfSync, randomBytes } from 'node:crypto';

const names = ['builtin', 'routing', 'demo'];
const encode = (data) => data.toString('base64');
const context = (salt, name, count) => Buffer.from(`TunnelLink/v1/${name}/${count}/${salt}`);
const derive = (key, salt, info) => Buffer.from(hkdfSync('sha256', key, salt, info, 32));

export function masterKey(hex) {
  if (typeof hex !== 'string' || !/^[a-fA-F0-9]{64}$/.test(hex))
    throw Error(
      'Built-in profiles require CONFIG_ENCRYPTION_KEY (32 random bytes as 64 hex characters).',
    );
  return Buffer.from(hex, 'hex');
}

// The master never ships. Runtime keys are scoped to this build and section.
export function sealProfiles(hex, profile, settings) {
  const key = masterKey(hex);
  const salt = randomBytes(32);
  const { demo, ...routing } = settings;
  const inputs = [profile, Buffer.from(JSON.stringify(routing))];
  if (demo !== undefined) inputs.push(Buffer.from(demo));
  const keys = [];
  try {
    const parts = inputs.map((input, i) => {
      const info = context(encode(salt), names[i], inputs.length);
      const derived = derive(key, salt, info);
      keys.push(derived);
      const nonce = randomBytes(12);
      const cipher = createCipheriv('aes-256-gcm', derived, nonce);
      cipher.setAAD(info);
      return encode(
        Buffer.concat([nonce, cipher.update(input), cipher.final(), cipher.getAuthTag()]),
      );
    });
    return {
      archive: JSON.stringify({ v: 1, salt: encode(salt), parts }),
      keys: Buffer.concat(keys),
    };
  } finally {
    key.fill(0);
    for (const derived of keys) derived.fill(0);
  }
}

export function openProfiles(hex, archive) {
  const key = masterKey(hex);
  try {
    const { v, salt, parts } = JSON.parse(archive);
    const rawSalt = Buffer.from(salt, 'base64');
    if (v !== 1 || rawSalt.length !== 32 || !Array.isArray(parts) || ![2, 3].includes(parts.length))
      throw Error();
    const result = {};
    for (const [i, part] of parts.entries()) {
      const data = Buffer.from(part, 'base64');
      if (data.length < 28 || encode(data) !== part) throw Error();
      const info = context(salt, names[i], parts.length);
      const derived = derive(key, rawSalt, info);
      try {
        const cipher = createDecipheriv('aes-256-gcm', derived, data.subarray(0, 12));
        cipher.setAAD(info);
        cipher.setAuthTag(data.subarray(-16));
        const plain = Buffer.concat([
          cipher.update(data.subarray(12, -16)),
          cipher.final(),
        ]).toString('utf8');
        result[names[i]] = i === 1 ? JSON.parse(plain) : plain;
      } finally {
        derived.fill(0);
      }
    }
    return result;
  } catch {
    throw Error('Invalid encrypted profile, authentication failed or wrong key.');
  } finally {
    key.fill(0);
  }
}
