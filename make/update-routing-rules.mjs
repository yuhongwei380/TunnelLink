import { createHash, randomUUID } from 'node:crypto';
import { writeFile, rename, mkdir } from 'node:fs/promises';
import { isIP } from 'node:net';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';

const root = fileURLToPath(new URL('../', import.meta.url));
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');
const dlc =
  'https://github.com/v2fly/domain-list-community/releases/latest/download/dlc.dat_plain.yml';
const ipRepo = 'gaoyifan/china-operator-ip';

export function compileRules(yaml, checksum, v4, v6, revision) {
  if (!/^[0-9a-f]{40}$/.test(revision)) throw Error('Invalid IP list commit');
  const sha256 = digest(yaml);
  if (checksum.trim().split(/\s+/)[0].toLowerCase() !== sha256)
    throw Error('Domain list checksum mismatch');
  const section = yaml.replaceAll('\r', '').split('\n  - name: "cn"\n')[1]?.split('\n  - name:')[0];
  if (!section) throw Error('Missing cn section');
  const rules = { domain: [], full: [], regexp: [] };
  for (const line of section.split('\n')) {
    if (!line.startsWith('      - ')) continue;
    const value = JSON.parse(line.slice(8)).split(':@')[0];
    const colon = value.indexOf(':');
    const kind = value.slice(0, colon),
      pattern = value.slice(colon + 1);
    if (
      !Object.hasOwn(rules, kind) ||
      !pattern ||
      pattern.length > 255 ||
      (kind !== 'regexp' && !/^[a-z0-9._-]+$/i.test(pattern))
    )
      throw Error('Invalid domain rule: ' + value);
    rules[kind].push(kind === 'regexp' ? pattern : pattern.toLowerCase());
  }
  const count = Object.values(rules).flat().length;
  if (count < 1000 || count !== Number(section.match(/length: (\d+)/)?.[1]))
    throw Error('Incomplete domain list');
  const networks = [];
  for (const [family, source] of [
    [4, v4],
    [6, v6],
  ]) {
    const lines = source.trim().split(/\r?\n/);
    if (lines.length < 100) throw Error('Incomplete IPv' + family + ' data');
    for (const cidr of lines) {
      const [ip, bits, ...extra] = cidr.split('/');
      if (
        extra.length ||
        isIP(ip) !== family ||
        !/^\d+$/.test(bits) ||
        Number(bits) < 8 ||
        Number(bits) > (family === 4 ? 32 : 128)
      )
        throw Error('Invalid network: ' + cidr);
      networks.push(cidr);
    }
  }
  return {
    source: { dlc, sha256, ipRepo, revision, ipv4: digest(v4), ipv6: digest(v6) },
    ...rules,
    networks,
  };
}

async function download(url) {
  const response = await fetch(url, {
    signal: AbortSignal.timeout(60000),
    headers: { 'User-Agent': 'TunnelLink-rule-builder' },
  });
  if (!response.ok) throw Error('Rule source returned ' + response.status);
  return response.text();
}
export async function updateRules(project = root) {
  const rev = JSON.parse(
    await download('https://api.github.com/repos/' + ipRepo + '/commits/ip-lists'),
  ).sha;
  const base = 'https://raw.githubusercontent.com/' + ipRepo + '/' + rev + '/';
  const inputs = await Promise.all(
    [dlc, dlc + '.sha256sum', base + 'china.txt', base + 'china6.txt'].map(download),
  );
  await saveRules(project, compileRules(...inputs, rev));
}
export async function saveRules(project, data) {
  const dir = path.join(project, 'resources/routing');
  await mkdir(dir, { recursive: true });
  const temp = path.join(dir, randomUUID() + '.tmp');
  await writeFile(temp, JSON.stringify(data) + '\n', { flag: 'wx' });
  await rename(temp, path.join(dir, 'cn.json'));
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await updateRules();
