import { randomBytes } from 'node:crypto';
import fs from 'node:fs/promises';
import { openProfiles } from './lib/config-crypto.mjs';

const [action, input, output, ...extra] = process.argv.slice(2);
const key = process.env.CONFIG_ENCRYPTION_KEY;
delete process.env.CONFIG_ENCRYPTION_KEY;
try {
  if (action === 'keygen' && !input) {
    console.log(randomBytes(32).toString('hex'));
  } else if (
    input &&
    !extra.length &&
    ((action === 'verify' && !output) || (action === 'decrypt' && output))
  ) {
    const data = openProfiles(key, await fs.readFile(input, 'utf8'));
    if (output)
      await fs.writeFile(output, JSON.stringify(data, null, 2) + '\n', { mode: 0o600, flag: 'wx' });
    console.log('Authenticated sections: ' + Object.keys(data).join(', '));
  } else
    throw Error(
      'Usage: node make/config-crypto.mjs keygen | verify <builtin.enc> | decrypt <builtin.enc> <new-private-file.json>',
    );
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
