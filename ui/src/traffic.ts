import type { VpnStats } from './types';

export type TrafficSample = Pick<VpnStats, 'bytesIn' | 'bytesOut' | 'uptime'> & { at: number };

export function transferRates(previous: TrafficSample | null, current: TrafficSample | null) {
  if (!previous || !current || current.uptime < previous.uptime) return;
  const seconds = (current.at - previous.at) / 1000;
  const received = current.bytesIn - previous.bytesIn;
  const sent = current.bytesOut - previous.bytesOut;
  if (seconds <= 0 || received < 0 || sent < 0) return;
  return { download: Math.round(received / seconds), upload: Math.round(sent / seconds) };
}
