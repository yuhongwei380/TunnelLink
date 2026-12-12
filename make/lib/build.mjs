import fs from 'node:fs/promises';
import fsSync, { createReadStream } from 'node:fs';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { parseArgs } from 'node:util';
import { buildEnvironment } from './paths.mjs';

import { sealProfiles } from './config-crypto.mjs';

const profileTarget = 'resources/settings/client.ovpn';

export function detectPlatform(value = 'auto', host = process.platform) {
  if (value !== 'auto') {
    if (value === 'windows' || value === 'macos') return value;
    throw new Error('The build platform must be windows, macos, or auto.');
  }
  const platform = { win32: 'windows', darwin: 'macos' }[host];
  if (!platform) throw new Error(`Unsupported OS: ${host}. Build on Windows or macOS.`);
  return platform;
}

export const editions = ['demo', 'developer'];

export function parseOptions(args) {
  const { values } = parseArgs({
    args,
    options: {
      platform: { type: 'string' },
      edition: { type: 'string' },
      'update-rules': { type: 'boolean' },
      'offline-rules': { type: 'boolean' },
      profile: { type: 'string' },
      'builtin-profile': { type: 'string' },
      'profile-import': { type: 'string' },
      'prepare-only': { type: 'boolean' },
      'force-engine': { type: 'boolean' },
      'skip-engine': { type: 'boolean' },
      'no-auto-install-deps': { type: 'boolean' },
      help: { type: 'boolean', short: 'h' },
    },
  });
  // Prevent a platform-specific wrapper from being redirected by a second flag.
  if (args.filter((arg) => arg === '--platform' || arg.startsWith('--platform=')).length > 1) {
    throw new Error('Specify --platform only once.');
  }
  if (values.platform && !['windows', 'macos', 'auto'].includes(values.platform)) {
    throw new Error('--platform must be windows, macos, or auto.');
  }
  if (values.edition !== undefined && ![...editions, 'all'].includes(values.edition))
    throw Error('Unknown --edition');
  if (
    values.edition &&
    (values.profile !== undefined ||
      values['builtin-profile'] !== undefined ||
      values['profile-import'] !== undefined)
  )
    throw Error('--edition cannot be combined with profile overrides');
  if (values['offline-rules'] && values['update-rules'])
    throw Error('Conflicting rule update options');
  if (values['force-engine'] && values['skip-engine']) {
    throw new Error('--force-engine and --skip-engine cannot be combined.');
  }
  return {
    ...Object.fromEntries(
      ['builtin-profile', 'profile-import'].map((key) => {
        const value = values[key];
        if (value !== undefined && !['enabled', 'disabled'].includes(value))
          throw new Error(`--${key} must be enabled or disabled.`);
        return [key === 'builtin-profile' ? 'builtinProfile' : 'profileImport', value];
      }),
    ),
    ...(values.edition && { edition: values.edition }),
    ...(values['update-rules'] && { updateRules: true }),
    platform: values.platform,
    profile: values.profile,
    prepareOnly: Boolean(values['prepare-only']),
    forceEngine: Boolean(values['force-engine']),
    skipEngine: Boolean(values['skip-engine']),
    noAutoInstallDeps: Boolean(values['no-auto-install-deps']),
    help: Boolean(values.help),
  };
}

export function assertBuildHost(platform, host = process.platform, arch = process.arch) {
  const requiredHost = { windows: 'win32', macos: 'darwin' }[platform];
  if (!requiredHost || host !== requiredHost) {
    throw new Error(
      `${platform} installers must be built on ${platform}. Use --prepare-only to prepare source on another OS.`,
    );
  }
  if (platform === 'windows' && arch !== 'x64') {
    throw new Error('Windows builds currently require an x64 Node.js environment.');
  }
  if (platform === 'macos' && !['x64', 'arm64'].includes(arch)) {
    throw new Error('macOS builds require an Intel or Apple Silicon Mac.');
  }
}

function run(
  command,
  args,
  { cwd, capture = false, env = process.env, allowFailure = false } = {},
) {
  const result = spawnSync(command, args, {
    cwd,
    env,
    encoding: 'utf8',
    stdio: capture ? ['ignore', 'pipe', 'pipe'] : 'inherit',
    windowsHide: true,
  });
  if (!allowFailure && (result.error || result.status !== 0)) {
    const detail = result.error?.message ?? result.stderr?.trim() ?? '';
    throw new Error(
      `${command} failed (exit ${result.status ?? 'unknown'})${detail ? `: ${detail}` : '.'}`,
    );
  }
  return result;
}

const git = (sourceDir, args, options = {}) =>
  run('git', ['-C', sourceDir, ...args], { capture: true, ...options });
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

async function hashFile(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

async function exists(file) {
  try {
    await fs.lstat(file);
    return true;
  } catch (error) {
    if (error.code === 'ENOENT') return false;
    throw error;
  }
}

export async function loadUpstream(root) {
  const upstream = JSON.parse(
    await fs.readFile(path.join(root, 'resources/settings/upstream.json'), 'utf8'),
  );
  if (
    typeof upstream.repository !== 'string' ||
    !upstream.repository ||
    upstream.repository.startsWith('-')
  ) {
    throw new Error('resources/settings/upstream.json must specify a repository URL.');
  }
  if (!/^[a-f0-9]{40}$/i.test(upstream.commit ?? '')) {
    throw new Error('resources/settings/upstream.json must pin a full 40-character commit.');
  }
  return { repository: upstream.repository, commit: upstream.commit.toLowerCase() };
}

export async function readProfile(file) {
  let contents;
  try {
    contents = await fs.readFile(file);
  } catch (error) {
    if (error.code === 'ENOENT') {
      throw new Error(
        `Private profile not found: ${file}. Create custom-config/client.ovpn or pass --profile PATH.`,
      );
    }
    throw error;
  }
  const text = contents.toString('utf8');
  if (!text.trim() || contents.includes(0))
    throw new Error('The private profile must be a non-empty text file.');
  // The app writes include_bytes!(client.ovpn) to a temporary file at runtime.
  // Referenced certificate/password files would not accompany that file.
  const fileOptions = new Set([
    'ca',
    'cert',
    'key',
    'extra-certs',
    'pkcs12',
    'tls-auth',
    'tls-crypt',
    'tls-crypt-v2',
    'crl-verify',
    'auth-user-pass',
    'askpass',
    'http-proxy-user-pass',
    'config',
    'cd',
  ]);
  let inlineBlock = null;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (inlineBlock) {
      if (line.toLowerCase() === `</${inlineBlock}>`) inlineBlock = null;
      continue;
    }
    const block = line.match(/^<([a-z0-9-]+)>$/i);
    if (block && fileOptions.has(block[1].toLowerCase())) {
      inlineBlock = block[1].toLowerCase();
      continue;
    }
    if (!line || /^[#;]/.test(line)) continue;
    const option = line.replace(/\s+[;#].*$/, '').match(/^(?:--)?([a-z0-9-]+)(?:\s+(.+))?$/i);
    if (
      option &&
      fileOptions.has(option[1].toLowerCase()) &&
      option[2] &&
      option[2] !== '[inline]'
    ) {
      throw new Error(
        `Profile directive "${option[1]}" references an external file. Embed its contents in the .ovpn profile before building.`,
      );
    }
  }
  return { contents, sha256: sha256(contents) };
}

export async function readBranding(file) {
  let contents;
  try {
    contents = await fs.readFile(file);
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
  let branding;
  try {
    branding = JSON.parse(contents.toString('utf8'));
  } catch {
    throw new Error(`Invalid JSON in ${file}.`);
  }
  if (
    !branding ||
    typeof branding !== 'object' ||
    typeof branding.appId !== 'string' ||
    !branding.appId.trim() ||
    typeof branding.productName !== 'string' ||
    !branding.productName.trim() ||
    !['CN', 'EN'].includes(
      String(branding.defaultLocale ?? 'CN')
        .trim()
        .toUpperCase(),
    )
  ) {
    throw new Error(`${file} must specify appId, productName and a CN or EN defaultLocale.`);
  }
  return contents;
}

export async function readLogPrivacy(file) {
  let contents;
  try {
    contents = await fs.readFile(file);
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
  let config;
  try {
    config = JSON.parse(contents.toString('utf8'));
  } catch {
    throw new Error(`Invalid JSON in ${file}.`);
  }
  const object = (value, allowed) =>
    value !== null &&
    typeof value === 'object' &&
    !Array.isArray(value) &&
    Object.keys(value).every((key) => key.startsWith('_comment') || allowed.includes(key));
  if (!object(config, ['builtinProfile', 'endpointAlias']))
    throw new Error(`${file}: invalid log privacy settings.`);
  if (config.endpointAlias != null)
    throw new Error(
      `${file}: endpointAlias is obsolete; use builtinProfile.enabled (true or false).`,
    );
  if (
    'builtinProfile' in config &&
    (!object(config.builtinProfile, ['enabled']) ||
      typeof config.builtinProfile.enabled !== 'boolean')
  )
    throw new Error(`${file}: builtinProfile.enabled must be a boolean (true or false).`);
  return contents;
}

function removeStaleBuildLock(lockPath) {
  try {
    const previous = fsSync.statSync(lockPath);
    let pid;
    try {
      pid = JSON.parse(fsSync.readFileSync(lockPath, 'utf8'))?.pid;
    } catch (error) {
      if (!(error instanceof SyntaxError)) throw error;
    }
    if (Number.isSafeInteger(pid) && pid > 0 && pid <= 0x7fff_ffff) {
      try {
        process.kill(pid, 0);
        return false;
      } catch (error) {
        // Lack of permission does not mean that the owner has exited.
        if (error.code === 'EPERM') return false;
        if (error.code !== 'ESRCH') throw error;
      }
    } else if (Date.now() - previous.mtimeMs < 30_000) {
      // Another process may still be writing its newly created lock metadata.
      return false;
    }
    const current = fsSync.statSync(lockPath);
    if (
      current.dev !== previous.dev ||
      current.ino !== previous.ino ||
      current.mtimeMs !== previous.mtimeMs ||
      current.size !== previous.size
    )
      return true;
    fsSync.unlinkSync(lockPath);
    console.log(`Removed stale build lock: ${lockPath}`);
    return true;
  } catch (error) {
    // A competing build may have already released or recovered this lock.
    if (error.code === 'ENOENT') return true;
    throw error;
  }
}

export async function withBuildLock(root, platform, action) {
  const directory = path.join(root, '.cache/work', platform);
  await fs.mkdir(directory, { recursive: true, mode: 0o700 });
  const lockPath = path.join(directory, 'build.lock');
  let lock;
  // Keep creation and metadata writing synchronous so concurrent calls in this
  // process cannot observe an empty lock while its owner is being recorded.
  for (;;) {
    try {
      lock = fsSync.openSync(lockPath, 'wx', 0o600);
      break;
    } catch (error) {
      if (error.code !== 'EEXIST') throw error;
      if (!removeStaleBuildLock(lockPath)) {
        throw new Error(
          `A ${platform} build is already locked: ${lockPath}. Wait for the running build to exit and retry; interrupted builds are recovered automatically.`,
        );
      }
    }
  }
  try {
    fsSync.writeFileSync(
      lock,
      JSON.stringify({ pid: process.pid, startedAt: new Date().toISOString() }),
    );
    return await action();
  } finally {
    const owned = fsSync.fstatSync(lock);
    fsSync.closeSync(lock);
    try {
      const current = fsSync.statSync(lockPath);
      if (current.dev === owned.dev && current.ino === owned.ino) fsSync.unlinkSync(lockPath);
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }
}

export async function prepareSource({ root, platform, upstream, profile }) {
  const sourceDir = path.join(root, '.cache/work', platform, 'source');
  await fs.mkdir(path.dirname(sourceDir), { recursive: true, mode: 0o700 });
  if (!(await exists(sourceDir))) {
    console.log(`Fetching upstream source for ${platform}...`);
    run('git', ['init', '--quiet', sourceDir], { capture: true });
    git(sourceDir, ['remote', 'add', 'origin', upstream.repository]);
    git(sourceDir, ['config', 'core.autocrlf', 'false']);
  }
  if (
    (await fs.lstat(sourceDir)).isSymbolicLink() ||
    !(await exists(path.join(sourceDir, '.git')))
  ) {
    throw new Error(`Source cache must be a dedicated Git checkout: ${sourceDir}`);
  }
  const topLevel = git(sourceDir, ['rev-parse', '--show-toplevel']).stdout.trim();
  if ((await fs.realpath(topLevel)) !== (await fs.realpath(sourceDir))) {
    throw new Error(`Unexpected repository at ${sourceDir}. Move this cache aside and retry.`);
  }
  if (git(sourceDir, ['remote', 'get-url', 'origin']).stdout.trim() !== upstream.repository) {
    throw new Error(
      `Cached origin does not match resources/settings/upstream.json. Move ${sourceDir} aside and retry.`,
    );
  }
  const head = git(sourceDir, ['rev-parse', '--verify', 'HEAD'], { allowFailure: true });
  // Upstream generators write LF on Windows. Compare normalized content rather
  // than porcelain status, which can report CRLF-only rewrites as modifications.
  const tracked =
    head.status === 0
      ? git(sourceDir, ['diff', '--no-ext-diff', '--no-renames', '--name-only', '-z', 'HEAD', '--'])
          .stdout
      : git(sourceDir, ['ls-files', '--cached', '-z']).stdout;
  const untracked = git(sourceDir, ['ls-files', '--others', '--exclude-standard', '-z']).stdout;
  const changes = (tracked + untracked).split('\0').filter(Boolean);
  if (
    changes.some(
      (file) => file !== profileTarget && file !== 'resources/settings/client-features.json',
    )
  ) {
    throw new Error(
      `Source cache has local changes outside ${profileTarget}. Preserve them and move ${sourceDir} aside before rebuilding.`,
    );
  }
  if (
    git(sourceDir, ['cat-file', '-e', `${upstream.commit}^{commit}`], { allowFailure: true })
      .status !== 0
  ) {
    git(sourceDir, ['fetch', '--depth=1', 'origin', upstream.commit], { capture: false });
  }
  if (head.status !== 0 || head.stdout.trim() !== upstream.commit) {
    if (head.status === 0 && changes.length) {
      // Only the profile is managed by this wrapper; other changes were rejected above.
      git(sourceDir, ['restore', '--source=HEAD', '--staged', '--worktree', '--', profileTarget]);
    }
    git(sourceDir, ['checkout', '--detach', upstream.commit]);
  }
  for (const relative of [
    profileTarget,
    'make/windows/package.ps1',
    'make/macos/package.sh',
    'package-lock.json',
  ]) {
    const file = path.join(sourceDir, relative);
    if (!(await exists(file)) || !(await fs.lstat(file)).isFile()) {
      throw new Error(`Pinned upstream is missing a required regular file: ${relative}`);
    }
  }
  const destination = path.join(sourceDir, profileTarget);
  if (
    (await fs.realpath(path.dirname(destination))) !==
    path.join(await fs.realpath(sourceDir), 'resources/settings')
  ) {
    throw new Error('The upstream settings directory must not point outside the source cache.');
  }
  if (!(await fs.readFile(destination)).equals(profile.contents)) {
    await fs.writeFile(destination, profile.contents, { mode: 0o600 });
  }
  await fs.chmod(destination, 0o600);
  return { root, sourceDir, platform, upstream, profileSha256: profile.sha256 };
}

export async function prepareLocalSource({
  root,
  platform,
  upstream,
  profile,
  branding,
  logPrivacy,
  routing,
  features,
  encryptionKey,
}) {
  const sourceDir = path.join(root, '.cache/work', platform, routing?.edition ?? '', 'source');
  const relativeSource = path.relative(root, sourceDir);
  if (!relativeSource || relativeSource.startsWith('..') || path.isAbsolute(relativeSource)) {
    throw new Error(`Unsafe local source directory: ${sourceDir}`);
  }
  const stagingDir = path.join(root, '.cache/staging', `source-${randomUUID()}`);
  await fs.mkdir(path.dirname(sourceDir), { recursive: true, mode: 0o700 });
  const hasBuiltin = features?.builtinProfile.enabled ?? profile.contents.length > 0;
  const settingsDir = path.join('resources', 'settings');
  const defaultRouting = { edition: 'custom', editable: true, policies: {} };
  let settings = routing;
  if (hasBuiltin && !settings) {
    const file = path.join(root, settingsDir, 'routing.json');
    settings = (await exists(file)) ? JSON.parse(await fs.readFile(file, 'utf8')) : defaultRouting;
  }
  const sealed = hasBuiltin ? sealProfiles(encryptionKey, profile.contents, settings) : null;
  const excludedRoots = new Set([
    '.git',
    '.cache',
    'node_modules',
    'custom-config',
    'private',
    'build_dist',
  ]);
  await fs.mkdir(path.dirname(stagingDir), { recursive: true, mode: 0o700 });
  try {
    await fs.mkdir(stagingDir, { mode: 0o700 });
    for (const name of await fs.readdir(root)) {
      if (excludedRoots.has(name)) continue;
      await fs.cp(path.join(root, name), path.join(stagingDir, name), {
        recursive: true,
        filter: (entry) => {
          const relative = path.relative(root, entry);
          return (
            relative !== path.join('ui/src-tauri', 'gen') &&
            !['routing.json', 'builtin.keys', 'builtin.enc'].some(
              (file) => relative === path.join(settingsDir, file),
            ) &&
            !relative.toLowerCase().endsWith('.ovpn') &&
            !path.basename(relative).startsWith('.env')
          );
        },
      });
    }
    const stagedProfile = path.join(stagingDir, profileTarget);
    if (!(await fs.lstat(path.join(root, profileTarget))).isFile()) {
      throw new Error(`The local source is missing ${profileTarget}.`);
    }
    await fs.writeFile(stagedProfile, '', { mode: 0o600 });
    const dir = path.join(stagingDir, settingsDir);
    await fs.writeFile(path.join(dir, 'routing.json'), JSON.stringify(defaultRouting));
    if (sealed) {
      await fs.writeFile(path.join(dir, 'builtin.enc'), sealed.archive, { mode: 0o600 });
      await fs.writeFile(path.join(dir, 'builtin.keys'), sealed.keys, { mode: 0o600 });
    }
    if (features) {
      await fs.writeFile(
        path.join(stagingDir, 'resources/settings/client-features.json'),
        JSON.stringify(features, null, 2),
      );
    }
    if (routing?.edition === 'demo') {
      await fs.writeFile(
        path.join(stagingDir, 'resources/routing/cn.json'),
        JSON.stringify({ domain: [], full: [], regexp: [], networks: [] }),
      );
    }
    if (branding) {
      await fs.writeFile(path.join(stagingDir, 'resources/settings/app-branding.json'), branding);
    }
    if (logPrivacy) {
      await fs.writeFile(path.join(stagingDir, 'resources/settings/log-privacy.json'), logPrivacy);
    }
    // Update source files in place: generated resources and node_modules belong
    // to this isolated tree and must survive subsequent snapshots.
    await syncLocalSource(stagingDir, sourceDir);
    // Seed prepared inputs once. A later build in the isolated tree may have
    // produced a newer cache than the repository root.
    for (const name of ['native', 'deps', 'tap-windows6']) {
      const input = path.join(root, '.cache', name);
      const destination = path.join(sourceDir, '.cache', name);
      if ((await exists(input)) && !(await exists(destination))) {
        await fs.cp(input, destination, { recursive: true });
      }
    }
  } finally {
    sealed?.keys.fill(0);
    await fs.rm(stagingDir, { recursive: true, force: true });
  }
  const destination = path.join(sourceDir, profileTarget);
  await fs.chmod(destination, 0o600);
  const prepared = { root, sourceDir, platform, upstream, profileSha256: profile.sha256 };
  if (sealed) {
    prepared.verifyEmbedded = async (targetDir) => {
      const executable =
        platform === 'windows'
          ? path.join(targetDir, 'x86_64-pc-windows-msvc/release/TunnelLink.exe')
          : path.join(targetDir, 'release/TunnelLink');
      const binary = await fs.readFile(executable);
      if (!binary.includes(sealed.archive))
        throw Error('Expected encrypted configuration missing from compiled client.');
      const { demo, ...policy } = settings;
      const privateData = [profile.contents, demo, JSON.stringify(policy), encryptionKey];
      if (privateData.some((data) => data && binary.includes(data)))
        throw Error('Plaintext built-in configuration detected in compiled client.');
    };
  }
  return prepared;
}

async function syncLocalSource(source, destination, relative = '') {
  const existing = (await exists(destination)) ? await fs.lstat(destination) : null;
  if (existing?.isSymbolicLink() || (existing && !existing.isDirectory())) {
    throw new Error(`Local build source must be a regular directory: ${destination}`);
  }
  await fs.mkdir(destination, { recursive: true });
  const entries = new Set(await fs.readdir(source));
  const preserved = (name) =>
    (!relative && ['.cache', 'node_modules'].includes(name)) ||
    path.join(relative, name) === path.join('ui/src-tauri', 'gen');
  for (const name of await fs.readdir(destination)) {
    if (!entries.has(name) && !preserved(name)) {
      await fs.rm(path.join(destination, name), { recursive: true, force: true });
    }
  }
  for (const name of entries) {
    const input = path.join(source, name);
    const output = path.join(destination, name);
    const stat = await fs.lstat(input);
    const previous = (await exists(output)) ? await fs.lstat(output) : null;
    if (stat.isDirectory() && previous?.isDirectory()) {
      await syncLocalSource(input, output, path.join(relative, name));
    } else if (
      !stat.isFile() ||
      !previous?.isFile() ||
      !(await fs.readFile(input)).equals(await fs.readFile(output))
    ) {
      if (previous) await fs.rm(output, { recursive: true, force: true });
      await fs.cp(input, output, { recursive: true });
    }
  }
}

export function packageInvocation(prepared, options, baseEnv = process.env) {
  const cacheRoot = path.join(prepared.root, '.cache');
  const sharedEnv = buildEnvironment(prepared.sourceDir, {
    ...baseEnv,
    TUNNEL_BUILD_CACHE_ROOT: cacheRoot,
  });
  if (prepared.platform === 'windows') {
    return {
      command: 'powershell.exe',
      args: [
        '-NoProfile',
        '-ExecutionPolicy',
        'Bypass',
        '-File',
        path.join(prepared.sourceDir, 'make/windows/package.ps1'),
        ...(options.forceEngine ? ['-ForceOpenVpnBuild'] : []),
        ...(options.skipEngine ? ['-SkipOpenVpnBuild'] : []),
        ...(options.noAutoInstallDeps ? ['-NoAutoInstallDeps'] : []),
      ],
      env: {
        ...sharedEnv,
        // Keep the native engine checkout beside the isolated source tree.
        // Git stores pack files below .git/objects, so nesting another
        // .cache/work/windows path inside source can exceed Windows' path
        // limit when the project itself lives in a deep directory.
        OPENVPN_ENGINE_WORK_ROOT: path.join(cacheRoot, 'work/windows'),
        OPENVPN_DEPENDENCY_CACHE_ROOT: path.join(cacheRoot, 'deps'),
        OPENVPN_BUILD_OUTPUT: path.join(prepared.sourceDir, '.cache/packaging'),
      },
    };
  }
  return {
    command: 'bash',
    args: [path.join(prepared.sourceDir, 'make/macos/package.sh')],
    env: {
      ...sharedEnv,
      OPENVPN_ENGINE_WORK_ROOT: path.join(cacheRoot, 'work/macos'),
      OPENVPN_BUILD_OUTPUT: path.join(prepared.sourceDir, '.cache/packaging'),
      FORCE_OPENVPN3_BUILD: options.forceEngine ? '1' : '0',
      SKIP_OPENVPN3_BUILD: options.skipEngine ? '1' : '0',
    },
  };
}

export async function buildPackage(prepared, options) {
  assertBuildHost(prepared.platform);
  // Require a report from this invocation so an old installer cannot pass as a new build.
  await fs.rm(path.join(prepared.sourceDir, '.cache/packaging/build-verification.json'), {
    force: true,
  });
  const invocation = packageInvocation(prepared, options);
  run(invocation.command, invocation.args, { cwd: prepared.sourceDir, env: invocation.env });
  await prepared.verifyEmbedded?.(invocation.env.CARGO_TARGET_DIR);
}

export async function collectArtifacts({ root, prepared }) {
  const upstreamDist = path.join(prepared.sourceDir, '.cache/packaging');
  const report = JSON.parse(
    await fs.readFile(path.join(upstreamDist, 'build-verification.json'), 'utf8'),
  );
  if (!Array.isArray(report.artifacts) || report.artifacts.length === 0) {
    throw new Error('The upstream build did not report any installers.');
  }
  const extension = prepared.platform === 'windows' ? '.exe' : '.dmg';
  const artifacts = [];
  const names = new Set();
  for (const entry of report.artifacts) {
    if (typeof entry.file !== 'string')
      throw new Error('Invalid installer path in upstream build report.');
    const file = path.resolve(prepared.sourceDir, entry.file);
    const name = path.basename(file);
    if (
      path.dirname(file) !== upstreamDist ||
      path.extname(file).toLowerCase() !== extension ||
      names.has(name)
    ) {
      throw new Error(
        'Upstream build reported an unexpected installer path or duplicate artifact.',
      );
    }
    names.add(name);
    const stat = await fs.lstat(file);
    if (
      !stat.isFile() ||
      stat.size === 0 ||
      stat.size !== entry.bytes ||
      (await hashFile(file)) !== entry.sha256
    ) {
      throw new Error(`Installer does not match the upstream build report: ${name}`);
    }
    artifacts.push({ file: name, bytes: stat.size, sha256: entry.sha256 });
  }
  const builtAt = new Date().toISOString();
  const outputDir = path.join(root, 'build_dist', prepared.platform, prepared.edition ?? '');
  await fs.mkdir(outputDir, { recursive: true, mode: 0o700 });
  // build_dist/<platform> holds exactly the installers of this build: repeated
  // builds replace the same-name installer in place, and stale files from
  // older versions or renamed products never pile up next to it.
  const current = new Set(artifacts.map((artifact) => artifact.file));
  for (const name of await fs.readdir(outputDir)) {
    if (!/\.(exe|dmg|msi)$/i.test(name) || current.has(name)) continue;
    await fs.rm(path.join(outputDir, name));
  }
  for (const artifact of artifacts) {
    await fs.copyFile(path.join(upstreamDist, artifact.file), path.join(outputDir, artifact.file));
    await fs.chmod(path.join(outputDir, artifact.file), 0o600);
  }
  const manifest = {
    builtAt,
    ...(prepared.edition && { edition: prepared.edition }),
    platform: prepared.platform,
    architecture: process.arch,
    upstream: prepared.upstream,
    profileSha256: prepared.profileSha256,
    clientFeatures: prepared.clientFeatures,
    ...(prepared.platform === 'macos' && report.macosVerification
      ? { macosVerification: report.macosVerification }
      : {}),
    artifacts,
  };
  await fs.writeFile(
    path.join(outputDir, 'build-info.json'),
    JSON.stringify(manifest, null, 2) + '\n',
    { mode: 0o600 },
  );
  // The installer under build_dist/<platform> is the only delivered copy. Remove the
  // intermediate copies left in the build cache so one build never leaves two
  // identical setups on disk.
  for (const name of await fs.readdir(upstreamDist)) {
    if (!/\.(exe|dmg|msi)$/i.test(name)) continue;
    await fs.rm(path.join(upstreamDist, name));
  }
  return { outputDir, manifest };
}
