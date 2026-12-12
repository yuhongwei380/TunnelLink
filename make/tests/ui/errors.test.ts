import test from 'node:test';
import assert from 'node:assert/strict';
import { isAuthenticationError, localizeConnectionError } from '../../../ui/src/errors.ts';
import { MESSAGES } from '../../../ui/src/messages.ts';

test('authentication failures use the active locale copy', () => {
  const error = 'Authentication failed. Check your username and password.';

  assert.equal(isAuthenticationError(error), true);
  assert.equal(localizeConnectionError(error, MESSAGES.zh), MESSAGES.zh.authenticationFailed);
  assert.equal(localizeConnectionError(error, MESSAGES.en), MESSAGES.en.authenticationFailed);
});

test('unrelated connection errors remain unchanged', () => {
  const error = 'Connection timed out. Check the connection logs.';

  assert.equal(isAuthenticationError(error), false);
  assert.equal(localizeConnectionError(error, MESSAGES.zh), error);
});

test('route denial, elevation and DNS policy failures are distinct', () => {
  for (const key of ['vpnElevation', 'routeDenied', 'dnsPolicyFailed'] as const)
    assert.equal(localizeConnectionError(MESSAGES.en[key], MESSAGES.zh), MESSAGES.zh[key]);
});

test('DNS route errors preserve adapter indexes in Chinese', () => {
  for (const key of ['vpnDnsRoute', 'localDnsRoute', 'vpnAdapterWait'] as const) {
    const suffix = key === 'vpnAdapterWait' ? '' : ' (IPv4 · 18 → 16)';
    assert.equal(
      localizeConnectionError(MESSAGES.en[key] + suffix, MESSAGES.zh),
      MESSAGES.zh[key] + suffix,
    );
  }
});
