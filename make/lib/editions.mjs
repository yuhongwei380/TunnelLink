import fs from 'node:fs/promises';
import path from 'node:path';
import { isIP } from 'node:net';
import { editions, readProfile } from './build.mjs';

async function policy(dir, mode) {
  let data;
  try {
    data = JSON.parse(await fs.readFile(path.join(dir, 'routing-policy.json'), 'utf8'));
  } catch (error) {
    if (error.code === 'ENOENT') return { mode };
    throw error;
  }
  if (!data || typeof data !== 'object' || Array.isArray(data))
    throw Error('Expected a routing policy object');
  const allowed = ['mode', 'location', 'forceVpn', 'forceDirect', 'regionUrl', 'vpnDns'];
  const invalid = () => {
    throw Error('Invalid routing-policy.json in ' + dir);
  };
  if (Object.keys(data).some((k) => !allowed.includes(k))) invalid();
  if (
    'mode' in data &&
    !['original', 'global', 'smart', 'include-only', 'china-direct'].includes(data.mode)
  )
    invalid();
  if ('location' in data && !['auto', 'china', 'overseas'].includes(data.location)) invalid();
  if (
    'regionUrl' in data &&
    (typeof data.regionUrl !== 'string' ||
      (data.regionUrl &&
        (!data.regionUrl.startsWith('https://') ||
          !URL.canParse(data.regionUrl) ||
          /[@#\s]/.test(data.regionUrl))))
  )
    invalid();
  for (const field of ['forceVpn', 'forceDirect', 'vpnDns']) {
    if (
      field in data &&
      (!Array.isArray(data[field]) ||
        data[field].some(
          (v) =>
            typeof v !== 'string' ||
            (field === 'vpnDns' ? !isIP(v) : !/^(DOMAIN|DOMAIN-SUFFIX|IP-CIDR),[^,\s]+$/.test(v)),
        ))
    )
      invalid();
  }
  if (
    (data.vpnDns?.length ?? 0) > 8 ||
    (data.forceVpn?.length ?? 0) + (data.forceDirect?.length ?? 0) > 512 ||
    Buffer.byteLength(JSON.stringify(data)) > 32768
  )
    invalid();
  return { mode, ...data };
}

export async function readEdition(root, edition) {
  if (!editions.includes(edition)) throw Error('Unknown --edition');
  const base = path.join(root, 'custom-config/profiles');
  const enterprise = path.join(base, 'enterprise');
  const demo = path.join(base, 'demo');
  const developer = edition === 'developer';
  const customer = edition === 'demo';
  const profile = await readProfile(path.join(customer ? demo : enterprise, 'client.ovpn'));
  const features = {
    builtinProfile: {
      enabled: true,
      displayName: customer ? 'Demo Gateway' : 'Enterprise Gateway',
      description: '',
    },
    profileImport: { enabled: developer },
  };
  const routing = {
    edition,
    editable: developer,
    policies: { builtin: customer ? { mode: 'original' } : await policy(enterprise, 'smart') },
  };
  if (developer) {
    const second = await readProfile(path.join(demo, 'client.ovpn'));
    if (second.sha256 === profile.sha256) throw Error('Enterprise and Demo profiles must differ');
    routing.demo = second.contents.toString('utf8');
    routing.policies.demo = await policy(demo, 'original');
  }
  return { profile, features, routing };
}
