import {
  ArrowDownLeft,
  ArrowUpRight,
  UserRoundCog,
  Clock3,
  Unplug,
  LoaderCircle,
  Route,
  Power,
  Server,
} from 'lucide-react';
import { formatBytes, formatTime } from '../format';
import type { Messages } from '../messages';
import { needsLocation } from '../hooks/useProfileRouting';
import type { RoutingPolicy, VpnAction, VpnState, VpnStats, VpnProfile } from '../types';
import release from '../../../resources/settings/openvpn3-release.json';

type Props = {
  profile?: VpnProfile;
  configuredRouting?: RoutingPolicy;
  connectedUsername?: string;
  status: VpnState;
  stats: VpnStats;
  statusError: string;
  busy: boolean;
  disabled: boolean;
  action: VpnAction;
  t: Messages;
  onToggle: () => void;
  onSwitchUser: () => void;
};

export function ConnectionOverview({
  profile,
  configuredRouting,
  connectedUsername,
  status,
  stats,
  statusError,
  busy,
  disabled,
  action,
  t,
  onToggle,
  onSwitchUser,
}: Props) {
  const connected = status === 'CONNECTED';
  const mode = connected ? stats.routingMode : configuredRouting?.mode;
  const pendingLocation = !connected && needsLocation(configuredRouting);
  const fallback = connected && configuredRouting?.mode === 'smart' && mode === 'original';
  const modeLabel = pendingLocation ? t.routingPending : mode ? t.routingModes[mode] : '—';
  const connecting = status === 'CONNECTING';
  const stopping = action === 'cancelling' || action === 'disconnecting';
  const connectionFailed = Boolean(statusError) && !connected && !connecting;
  const statusLabel = stopping
    ? action === 'cancelling'
      ? t.cancelling
      : t.disconnecting
    : connected
      ? t.connected
      : connecting
        ? t.connecting
        : connectionFailed
          ? t.connectionFailed
          : t.offline;

  return (
    <div className="page-content connection-page">
      <section
        className={`connection-card ${connected ? 'is-connected' : connecting ? 'is-connecting' : connectionFailed ? 'has-error' : ''}`}
        data-phase={
          stopping
            ? action
            : connecting
              ? 'connecting'
              : connected
                ? 'connected'
                : connectionFailed
                  ? 'failed'
                  : 'idle'
        }
        aria-label={t.status}
      >
        <div className="connection-copy">
          <div className="connection-heading">
            <div className="connection-heading-identity">
              <h3 title={profile?.displayName || t.overview}>
                {profile?.displayName || t.overview}
              </h3>
            </div>
            <div className="connection-heading-controls">
              <span
                className={`status-badge ${connectionFailed ? 'status-error' : ''}`}
                role="status"
              >
                <i aria-hidden="true" />
                <span key={statusLabel} className="connection-label">
                  {statusLabel}
                </span>
              </span>
            </div>
          </div>
          {profile?.requiresAuth && (
            <div className="connection-account-row">
              <div className="connection-account-info">
                <span>{t.currentUser}</span>
                <strong title={connectedUsername}>{connectedUsername || '—'}</strong>
              </div>
              <button
                type="button"
                className="switch-user-button"
                onClick={onSwitchUser}
                disabled={disabled || busy || connecting || stopping}
                aria-haspopup="dialog"
                aria-label={t.switchUser}
                title={t.switchUser}
              >
                <UserRoundCog size={16} aria-hidden="true" />
                {t.switchUser}
              </button>
            </div>
          )}
          <p className="connection-state-copy">
            {connected ? t.connectedDesc : connecting ? t.connectingDesc : t.offlineDesc}
          </p>
          <div className="connection-action-row">
            <button
              className={`connection-action ${connected || connecting ? 'secondary-action' : ''}`}
              onClick={onToggle}
              disabled={disabled || busy}
              aria-busy={busy || connecting}
            >
              <span key={`${status}-${action}`} className="connection-button-content">
                {busy || connecting || stopping ? (
                  <LoaderCircle size={18} className="spin" />
                ) : connected ? (
                  <Unplug size={18} />
                ) : (
                  <Power size={18} />
                )}
                {stopping
                  ? statusLabel
                  : connected
                    ? t.disconnect
                    : connecting
                      ? t.cancel
                      : t.connect}
              </span>
            </button>
          </div>
        </div>
      </section>

      <section className={`details-card ${connected ? 'is-connected' : ''}`} aria-label={t.gateway}>
        <div className="details-card-main">
          <div className="panel-heading">
            <span className="eyebrow">{t.gateway}</span>
            {fallback && <span className="gateway-fallback">{t.routingFallback}</span>}
          </div>
          <div className="gateway-identity">
            <span className="gateway-icon">
              <Server size={23} strokeWidth={1.6} />
            </span>
            <div>
              <h3>{profile?.displayName || t.gatewayName}</h3>
              <p>{profile ? profile.description : t.gatewayDesc}</p>
            </div>
          </div>
          <div className="gateway-net">
            <div className="gateway-net-item">
              <span>{t.assignedIp}</span>
              <strong title={stats.assignedIp ?? undefined}>{stats.assignedIp || '—'}</strong>
            </div>
            <div className="gateway-net-item">
              <span>{t.gatewayAddress}</span>
              <strong title={stats.gatewayAddress ?? undefined}>
                {stats.gatewayAddress || '—'}
              </strong>
            </div>
            {connected && (
              <div className="gateway-net-item">
                <span>{t.gatewayDns}</span>
                <strong className="vpn-dns" title={stats.vpnDns?.join(', ')}>
                  {stats.vpnDns?.join(', ') || (stats.vpnDns ? t.noVpnDns : t.unknownVpnDns)}
                </strong>
              </div>
            )}
            <div className="gateway-net-item gateway-routing">
              <span>{connected ? t.routingActive : t.routingLabel}</span>
              <strong title={modeLabel} data-warning={pendingLocation || fallback}>
                <Route size={14} aria-hidden />
                {modeLabel}
              </strong>
            </div>
          </div>
          <div className="gateway-detail">
            <span>{t.protocol}</span>
            <strong>
              OpenVPN 3 <span>/ {release.version}</span>
            </strong>
          </div>
        </div>
        <div className="details-card-session">
          <div className="section-caption">
            <h3>{t.session}</h3>
            <span>
              {connected
                ? stats.metricsAvailable
                  ? t.sessionDesc
                  : t.metricsUnavailable
                : connecting
                  ? t.connecting
                  : t.waiting}
            </span>
          </div>
          <div className="metrics-grid">
            <div className="metric-card">
              <div className="metric-label">
                <span>{t.duration}</span>
                <span className="metric-icon">
                  <Clock3 size={17} />
                </span>
              </div>
              <strong className="time-value">{connected ? formatTime(stats.uptime) : '—'}</strong>
              <small>{t.durationHint}</small>
            </div>
            <div className="metric-card">
              <div className="metric-label">
                <span>{t.download}</span>
                <span className="transfer-rate teal" title={t.downloadSpeed}>
                  <ArrowDownLeft size={14} aria-hidden />
                  {connected && stats.rates ? `${formatBytes(stats.rates.download)}/s` : '—'}
                </span>
              </div>
              <strong>
                {connected && stats.metricsAvailable ? (
                  formatBytes(stats.bytesIn)
                ) : (
                  <span className="metric-placeholder">{connected ? t.noData : '—'}</span>
                )}
              </strong>
              <small>
                {stats.metricsAvailable
                  ? t.transferHint
                  : connected
                    ? t.metricsUnavailable
                    : t.waiting}
              </small>
            </div>
            <div className="metric-card">
              <div className="metric-label">
                <span>{t.upload}</span>
                <span className="transfer-rate blue" title={t.uploadSpeed}>
                  <ArrowUpRight size={14} aria-hidden />
                  {connected && stats.rates ? `${formatBytes(stats.rates.upload)}/s` : '—'}
                </span>
              </div>
              <strong>
                {connected && stats.metricsAvailable ? (
                  formatBytes(stats.bytesOut)
                ) : (
                  <span className="metric-placeholder">{connected ? t.noData : '—'}</span>
                )}
              </strong>
              <small>
                {stats.metricsAvailable
                  ? t.transferHint
                  : connected
                    ? t.metricsUnavailable
                    : t.waiting}
              </small>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
