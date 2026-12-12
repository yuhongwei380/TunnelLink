import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { createTempDirectory } from '../lib/paths.mjs';
import { runBuild } from '../build.mjs';
import { parseOptions } from '../lib/build.mjs';
import { compileRules } from '../update-routing-rules.mjs';
import { createHash, randomBytes } from 'node:crypto';
import { openProfiles, sealProfiles } from '../lib/config-crypto.mjs';
const encryptionKey = randomBytes(32).toString('hex');

test('editions isolate profiles and private rules with isolated staging directories', async (t) => {
  const root = await createTempDirectory('routing-editions-');
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const write = async (file, data) => {
    const p = path.join(root, file);
    await fs.mkdir(path.dirname(p), { recursive: true });
    await fs.writeFile(p, data);
  };
  await write('resources/settings/client.ovpn', 'client\n');
  await write('resources/settings/log-privacy.json', '{"builtinProfile":{"enabled":true}}');
  await write('resources/settings/routing.json', '{"edition":"custom"}');
  await write('resources/routing/cn.json', '{"domain":["cn"]}');
  for (const name of ['enterprise', 'demo']) {
    await write(
      'custom-config/profiles/' + name + '/client.ovpn',
      'client\nremote ' + name + '.test\nauth-user-pass\n',
    );
  }
  await write(
    'custom-config/profiles/enterprise/routing-policy.json',
    '{"forceVpn":["DOMAIN,private.corp"]}',
  );
  const run = async (edition) => {
    await runBuild(['--platform', 'windows', '--prepare-only', '--edition', edition], {
      root,
      localSource: true,
      encryptionKey,
    });
    const read = (file) =>
      fs.readFile(
        path.join(root, '.cache/work/windows', edition, 'source/resources', file),
        'utf8',
      );
    assert.equal(await read('settings/client.ovpn'), '');
    const archive = await read('settings/builtin.enc');
    assert.doesNotMatch(
      archive + (await read('settings/routing.json')),
      /private\.corp|enterprise\.test|demo\.test/,
    );
    const { builtin, demo, routing } = openProfiles(encryptionKey, archive);
    return {
      profile: builtin,
      routing: { ...routing, demo },
      features: JSON.parse(await read('settings/client-features.json')),
      domains: JSON.parse(await read('routing/cn.json')).domain,
    };
  };
  const dev = await run('developer');
  assert.match(dev.profile, /enterprise.test/);
  assert.match(dev.routing.demo, /demo.test/);
  assert.equal(dev.routing.policies.builtin.mode, 'smart');
  assert.equal(dev.routing.policies.demo.mode, 'original');
  assert.equal(dev.features.profileImport.enabled, true);
  const demo = await run('demo');
  assert.match(demo.profile, /demo.test/);
  assert.doesNotMatch(JSON.stringify(demo), /private\.corp|enterprise\.test/);
  assert.deepEqual(demo.domains, []);
  assert.equal(demo.features.profileImport.enabled, false);
  assert.equal(demo.routing.editable, false);
  assert.equal(demo.routing.demo, undefined);
  assert.deepEqual(dev.domains, ['cn']);
  assert.equal(dev.routing.editable, true);
  assert.match(JSON.stringify(dev.routing), /private\.corp/);
  assert.throws(() => parseOptions(['--edition', 'employee']), /Unknown --edition/);
  assert.throws(() => parseOptions(['--edition', 'demo', '--profile', 'company.ovpn']));
  assert.throws(() => parseOptions(['--edition', 'unknown']));
  for (const platform of ['windows', 'macos']) {
    await runBuild(['--platform', platform, '--prepare-only', '--edition=all', '--offline-rules'], {
      root,
      localSource: true,
      encryptionKey,
    });
    assert.deepEqual((await fs.readdir(path.join(root, '.cache/work', platform))).sort(), [
      'demo',
      'developer',
    ]);
  }
  await write('custom-config/profiles/enterprise/routing-policy.json', '{"mode":"unrecognised"}');
  await assert.rejects(run('developer'), /Invalid routing-policy/);
});
test('routing database rejects corrupt or partial sources', () => {
  const sha = createHash('sha256').update('test').digest('hex');
  const revision = '1'.repeat(40);
  assert.throws(() => compileRules('changed', sha, '', '', revision), /checksum/);
  assert.throws(() => compileRules('test', sha, '', '', revision), /cn section/);
});

test('built-in bundle requires a master key and authenticates independent sections', () => {
  const profile = Buffer.from('client\nremote gateway.invalid');
  const settings = { edition: 'developer', demo: 'client\nremote demo.invalid' };
  for (const missing of [undefined, '', 'xyz', 'a'.repeat(63)])
    assert.throws(() => sealProfiles(missing, profile, settings), /CONFIG_ENCRYPTION_KEY/);
  const a = sealProfiles(encryptionKey, profile, settings);
  const b = sealProfiles(encryptionKey, profile, settings);
  assert.notEqual(a.archive, b.archive);
  assert.notDeepEqual(a.keys, b.keys);
  assert.equal(a.keys.length, 96);
  assert.ok(!a.keys.includes(Buffer.from(encryptionKey, 'hex')));
  assert.throws(() => openProfiles(randomBytes(32).toString('hex'), a.archive), /authentication/);
  for (const tamper of [
    (v) => v.parts.pop(),
    (v) => v.parts.reverse(),
    (v) => v.v++,
    (v) => (v.salt = 'x'),
    (v) => (v.parts[0] = v.parts[1]),
  ]) {
    const v = JSON.parse(a.archive);
    tamper(v);
    assert.throws(() => openProfiles(encryptionKey, JSON.stringify(v)), /authentication/);
  }
});
