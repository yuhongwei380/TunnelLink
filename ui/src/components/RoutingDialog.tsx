import { needsLocation, type ProfileRouting } from '../hooks/useProfileRouting';
import { useEffect, useState } from 'react';
import {
  Route,
  X,
  FileText,
  Globe,
  Building2,
  MapPin,
  LocateFixed,
  Plane,
  Network,
  AlertCircle,
} from 'lucide-react';
import { RoutingSelect } from './RoutingSelect';
import { useDialog } from '../hooks/useDialog';
import type { VpnProfile, RoutingPolicy, RoutingMode, VpnStats } from '../types';

type Props = {
  routing: ProfileRouting;
  connectedStats?: VpnStats;
  profile: VpnProfile;
  cn: boolean;
  locked: boolean;
  editable: boolean;
};

export function RoutingDialog({ routing, connectedStats, profile, cn, locked, editable }: Props) {
  const [policy, setPolicy] = useState<RoutingPolicy | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [target, setTarget] = useState('');
  const [preview, setPreview] = useState('');
  const { open, setOpen } = routing;
  useEffect(() => {
    if (!open) return;
    setPreview('');
    setError('');
    setPolicy(routing.policy ?? null);
    if (routing.policy) return;
    let disposed = false;
    window
      .vpn!.routingPolicy(profile.id, profile.revision)
      .then((p) => {
        if (!disposed) setPolicy(p);
      })
      .catch((e) => {
        if (!disposed) setError(String(e));
      });
    return () => {
      disposed = true;
    };
  }, [open, profile.id, profile.revision, routing.policy]);
  const dialog = useDialog(open);
  const modes: Record<RoutingMode, string> = cn
    ? {
        original: '遵循原始配置',
        smart: '智能分流',
        global: '全局走企业网关',
        'china-direct': '国内直连',
        'include-only': '仅企业资源',
      }
    : {
        original: 'Original profile',
        smart: 'Smart routing',
        global: 'Full tunnel',
        'china-direct': 'Direct in mainland China',
        'include-only': 'Corporate resources only',
      };
  const locations = cn
    ? { auto: '自动识别', china: '中国大陆', overseas: '海外及其他地区' }
    : { auto: 'Automatic', china: 'Mainland China', overseas: 'Other regions' };
  const labels = cn
    ? { vpn: '企业网关', direct: '本地网络', original: '遵循原始配置' }
    : { vpn: 'Enterprise gateway', direct: 'Local network', original: 'Original profile' };
  const clean = (p: RoutingPolicy) => ({
    ...p,
    forceVpn: p.forceVpn.map((v) => v.trim()).filter(Boolean),
    forceDirect: p.forceDirect.map((v) => v.trim()).filter(Boolean),
    vpnDns: p.vpnDns.map((v) => v.trim()).filter(Boolean),
    regionUrl: p.regionUrl.trim(),
  });
  const change = (patch: Partial<RoutingPolicy>) => {
    if (policy) setPolicy({ ...policy, ...patch });
    setPreview('');
    setError('');
  };
  const perform = async (fn: () => Promise<void>) => {
    setError('');
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const close = () => {
    if (!busy) setOpen(false);
  };
  const auto = policy?.mode === 'smart' && policy.location === 'auto';
  const effective = connectedStats?.routingMode;
  const fallback = auto && effective === 'original';
  const previewMode = effective ?? policy?.mode;
  const empty = cn ? '未设置' : 'Not set';
  return (
    <>
      <button
        className="profile-toolbar-button"
        disabled={busy || !!profile.error || routing.loading}
        onClick={() => setOpen(true)}
      >
        <Route size={16} />
        {cn ? '分流' : 'Routing'}
      </button>
      <dialog
        className="profile-dialog routing-dialog"
        ref={dialog}
        onCancel={close}
        aria-labelledby="routing-title"
      >
        <div className="profile-picker-row">
          <h2 id="routing-title">{cn ? '流量分流' : 'Traffic routing'}</h2>
          <button className="dialog-close" aria-label={cn ? '关闭' : 'Close'} onClick={close}>
            <X size={18} />
          </button>
        </div>
        <p className="profile-description">
          {profile.displayName} ·{' '}
          {locked
            ? cn
              ? '断开连接后可编辑'
              : 'Disconnect to edit'
            : editable
              ? cn
                ? '仅此配置生效'
                : 'Applies only to this profile'
              : cn
                ? '由管理员管理'
                : 'Managed by your administrator'}
        </p>
        {policy && (
          <>
            {connectedStats ? (
              <section className="routing-summary">
                <div className="routing-effective">
                  <Route size={18} />
                  {cn ? '当前生效' : 'In use'}
                  <strong>{effective ? modes[effective] : cn ? '等待状态' : 'Pending'}</strong>
                </div>
                {fallback && (
                  <div className="routing-notice">
                    <AlertCircle size={16} />
                    <span>
                      {cn
                        ? (policy.regionUrl
                            ? '地区识别失败，本次沿用原始配置。'
                            : '未设置公网 IP 查询地址，本次沿用原始配置。') +
                          '如需国内直连，请断开后将网络环境设为“中国大陆”。'
                        : 'Region unavailable. The original profile is active. Disconnect and select your region to enable split routing.'}
                    </span>
                  </div>
                )}
                <dl>
                  <dt>{cn ? '分流模式' : 'Configured mode'}</dt>
                  <dd>{modes[policy.mode]}</dd>
                  {policy.mode === 'smart' && (
                    <>
                      <dt>{cn ? '网络环境' : 'Location'}</dt>
                      <dd>{locations[policy.location]}</dd>
                    </>
                  )}
                  {auto && (
                    <>
                      <dt>{cn ? '公网 IP 查询地址' : 'IP endpoint'}</dt>
                      <dd>{policy.regionUrl || empty}</dd>
                    </>
                  )}
                  <dt>{cn ? '企业网关 DNS' : 'Enterprise gateway DNS'}</dt>
                  <dd>{connectedStats.vpnDns?.join(', ') || (cn ? '未报告' : 'Not reported')}</dd>
                  {policy.mode !== 'original' && policy.mode !== 'global' && (
                    <>
                      <dt>{cn ? '强制走企业网关的规则' : 'Enterprise gateway rules'}</dt>
                      <dd>{policy.forceVpn.join('\n') || empty}</dd>
                      <dt>{cn ? '本地直连规则' : 'Direct rules'}</dt>
                      <dd>{policy.forceDirect.join('\n') || empty}</dd>
                    </>
                  )}
                </dl>
              </section>
            ) : (
              <fieldset disabled={locked || busy}>
                <RoutingSelect
                  label={cn ? '分流模式' : 'Mode'}
                  options={modes}
                  icons={{
                    original: FileText,
                    smart: Route,
                    global: Globe,
                    'china-direct': Network,
                    'include-only': Building2,
                  }}
                  hints={
                    cn
                      ? {
                          original: '按 OVPN 配置连接',
                          smart: '根据网络环境选择出口',
                          global: '默认通过企业网关访问',
                          'china-direct': '国内直连，海外走企业网关',
                          'include-only': '仅指定资源走企业网关',
                        }
                      : {
                          original: 'Use OVPN settings',
                          smart: 'Choose by location',
                          global: 'Use the enterprise gateway by default',
                          'china-direct': 'Route foreign sites via the enterprise gateway',
                          'include-only': 'Only selected resources use the enterprise gateway',
                        }
                  }
                  disabled={locked || busy || !editable}
                  value={policy.mode}
                  onChange={(mode) => change({ mode })}
                />
                {policy.mode === 'smart' && (
                  <>
                    <RoutingSelect<RoutingPolicy['location']>
                      label={cn ? '网络环境' : 'Location'}
                      options={locations}
                      icons={{ auto: LocateFixed, china: MapPin, overseas: Plane }}
                      hints={
                        cn
                          ? {
                              auto: '需要公网 IP 查询地址',
                              china: '国内直连，海外走企业网关',
                              overseas: '默认使用本地 DNS 和网络',
                            }
                          : {
                              auto: 'Requires an IP endpoint',
                              china: 'Direct in mainland China',
                              overseas: 'Use local DNS by default',
                            }
                      }
                      disabled={locked || busy}
                      value={policy.location}
                      onChange={(location) => change({ location })}
                    />
                    {auto && (
                      <>
                        <label>
                          {cn ? '公网 IP 查询地址' : 'Public IP endpoint'}
                          <input
                            disabled={!editable}
                            type="url"
                            placeholder={
                              cn ? '填写企业提供的 HTTPS 地址' : 'Enter your HTTPS endpoint'
                            }
                            value={policy.regionUrl}
                            onChange={(e) => change({ regionUrl: e.target.value })}
                          />
                        </label>
                        {!policy.regionUrl.trim() ? (
                          <div className="routing-notice">
                            <AlertCircle size={16} />
                            <span>
                              {cn
                                ? '请选择“中国大陆”或“海外及其他地区”。自动识别需要企业提供的查询地址，未设置时无法连接。'
                                : 'Select Mainland China or Other regions. Automatic detection requires a company IP endpoint before connecting.'}
                            </span>
                          </div>
                        ) : (
                          <small>
                            {cn
                              ? '连接前查询出口 IP。识别失败将暂停连接，请手动选择网络环境。'
                              : 'Checks your IP before connecting. If detection fails, select a location manually.'}
                          </small>
                        )}
                      </>
                    )}
                  </>
                )}
                {policy.mode !== 'original' && (
                  <>
                    <label>
                      {cn
                        ? '企业网关 DNS（留空自动获取）'
                        : 'Enterprise gateway DNS (blank for automatic)'}
                      <input
                        disabled={!editable}
                        placeholder={
                          cn
                            ? '自动获取，手动填写时用逗号分隔'
                            : 'Automatic, or enter comma-separated addresses'
                        }
                        value={policy.vpnDns.join(',')}
                        onChange={(e) => change({ vpnDns: e.target.value.split(',') })}
                      />
                    </label>
                    {policy.mode !== 'global' && (
                      <>
                        {(['forceVpn', 'forceDirect'] as const).map((key) => (
                          <label key={key}>
                            {key === 'forceVpn'
                              ? cn
                                ? '强制走企业网关'
                                : 'Always via enterprise gateway'
                              : cn
                                ? '本地直连'
                                : 'Always direct'}
                            <textarea
                              spellCheck={false}
                              disabled={!editable}
                              rows={3}
                              value={policy[key].join('\n')}
                              placeholder={
                                'DOMAIN,git.example.com\nDOMAIN-SUFFIX,example.org\nIP-CIDR,192.168.16.0/24'
                              }
                              onChange={(e) => change({ [key]: e.target.value.split('\n') })}
                            />
                          </label>
                        ))}
                        <small>
                          {cn
                            ? '每行一条规则。企业网关规则优先，域名请使用 ASCII 或 Punycode。'
                            : 'One rule per line. Enterprise gateway rules take precedence. Use ASCII or Punycode domains.'}
                        </small>
                      </>
                    )}
                  </>
                )}
              </fieldset>
            )}
            {previewMode && previewMode !== 'original' && (!auto || effective) && (
              <div className="profile-picker-row">
                <input
                  aria-label={cn ? '测试目标' : 'Test target'}
                  placeholder={cn ? '输入域名或 IP' : 'Domain or IP'}
                  value={target}
                  onChange={(e) => {
                    setTarget(e.target.value);
                    setPreview('');
                  }}
                />
                <button
                  disabled={!target || busy}
                  onClick={() =>
                    void perform(async () =>
                      setPreview(
                        await window.vpn!.routingPreview(
                          { ...clean(policy), mode: previewMode },
                          target,
                        ),
                      ),
                    )
                  }
                >
                  {cn ? '预览规则' : 'Preview'}
                </button>
                <output>{labels[preview as keyof typeof labels]}</output>
              </div>
            )}
          </>
        )}
        {error && <p role="alert">{error}</p>}
        <div className="profile-picker-row routing-actions">
          <button onClick={close} disabled={busy}>
            {cn ? '关闭' : 'Close'}
          </button>
          {!locked && policy && (
            <button
              className="save"
              disabled={busy || needsLocation(policy)}
              onClick={() =>
                void perform(async () => {
                  routing.onSaved(
                    await window.vpn!.routingPolicy(profile.id, profile.revision, clean(policy)),
                  );
                  setOpen(false);
                })
              }
            >
              {cn ? '保存' : 'Save'}
            </button>
          )}
        </div>
      </dialog>
    </>
  );
}
