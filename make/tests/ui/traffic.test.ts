import test from 'node:test';
import assert from 'node:assert/strict';
import { transferRates } from '../../../ui/src/traffic.ts';

const start = { at: 1000, uptime: 12, bytesIn: 6000, bytesOut: 4000 };

test('gateway throughput uses actual poll intervals and shows zero when idle', () => {
  const next = { at: 2500, uptime: 14, bytesIn: 9072, bytesOut: 4768 };
  assert.deepEqual(transferRates(start, next), { download: 2048, upload: 512 });
  assert.deepEqual(transferRates(next, { ...next, at: 3500 }), { download: 0, upload: 0 });
});

test('gateway throughput needs two valid samples from the same session', () => {
  assert.equal(transferRates(null, start), undefined);
  assert.equal(transferRates(start, null), undefined);
  assert.equal(transferRates(start, start), undefined);
  assert.equal(transferRates(start, { ...start, at: 2000, uptime: 0 }), undefined);
  assert.equal(transferRates(start, { ...start, at: 2000, bytesIn: 0 }), undefined);
  assert.equal(transferRates(start, { ...start, at: 2000, bytesOut: 0 }), undefined);
});
