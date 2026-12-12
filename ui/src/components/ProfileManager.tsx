import { useState } from 'react';
import { FileUp, Plus, Settings2, X } from 'lucide-react';
import { useDialog } from '../hooks/useDialog';
import type { ProfileList, VpnStats } from '../types';
import type { ProfileRouting } from '../hooks/useProfileRouting';
import { RoutingDialog } from './RoutingDialog';
import { ProfileSelect } from './ProfileSelect';

type Props = {
  data: ProfileList | null;
  routing: ProfileRouting;
  connectedStats?: VpnStats;
  locale: 'zh' | 'en';
  locked: boolean;
  canSwitch?: boolean;
  pending: boolean;
  onAction: (
    action: 'import' | 'select' | 'rename' | 'delete',
    id?: string,
    name?: string,
  ) => Promise<boolean>;
};

export function EmptyProfiles({
  canImport,
  locale,
  pending,
  onAction,
}: Pick<Props, 'locale' | 'pending' | 'onAction'> & { canImport: boolean }) {
  const cn = locale === 'zh';
  return (
    <section className="empty-profiles">
      <FileUp size={34} aria-hidden="true" />
      <h2>{cn ? '尚未添加连接配置' : 'No connection profiles'}</h2>
      <p>
        {canImport
          ? cn
            ? '导入管理员提供的 .ovpn 文件即可连接。导入时可选择外部证书。'
            : 'Import an .ovpn file from your administrator. You can select external certificates during import.'
          : cn
            ? '请联系管理员获取连接配置。'
            : 'Contact your administrator for a connection profile.'}
      </p>
      {canImport && (
        <button disabled={pending} onClick={() => void onAction('import')}>
          <Plus size={17} />
          {cn ? '导入配置文件' : 'Import profile'}
        </button>
      )}
    </section>
  );
}

export function ProfileManager({
  data,
  routing,
  connectedStats,
  locale,
  locked,
  pending,
  onAction,
  canSwitch,
}: Props) {
  const cn = locale === 'zh';
  const [open, setOpen] = useState(false);
  const [operation, setOperation] = useState<{ id: string; action: 'rename' | 'delete' } | null>(
    null,
  );
  const [error, setError] = useState('');
  const [name, setName] = useState('');
  function reset() {
    setOperation(null);
    setError('');
  }
  function close() {
    if (pending) return;
    reset();
    setOpen(false);
  }
  async function submit() {
    if (!operation || pending || locked) return;
    setError('');
    try {
      const success = await onAction(
        operation.action,
        operation.id,
        operation.action === 'rename' ? name.trim() : undefined,
      );
      if (success) reset();
    } catch (e) {
      setError(
        (e instanceof Error ? e.message : String(e)) ||
          (cn ? '操作失败，请重试' : 'Please try again.'),
      );
    }
  }

  const dialog = useDialog(open);
  const selected = data?.profiles.find((p) => p.id === data.selectedProfileId);
  if (data?.edition === 'demo') return null;
  return (
    <section className="profile-panel" aria-label={cn ? '连接配置' : 'Connection profiles'}>
      <div className="profile-picker-row">
        {data?.edition === 'employee' ? (
          <strong className="profile-select-value">{selected?.displayName}</strong>
        ) : (
          <>
            <span className="profile-picker-label">
              {canSwitch
                ? cn
                  ? '切换连接'
                  : 'Switch gateway'
                : cn
                  ? '连接配置'
                  : 'Connection profile'}
            </span>
            <ProfileSelect
              profiles={data?.profiles || []}
              selectedId={data?.selectedProfileId || null}
              locale={locale}
              disabled={(locked && !canSwitch) || pending || !data}
              onSelect={(id) => void onAction('select', id)}
            />
          </>
        )}
        <div className="profile-toolbar-actions">
          {selected && (
            <RoutingDialog
              key={selected.id + selected.revision}
              routing={routing}
              profile={selected}
              connectedStats={connectedStats}
              cn={cn}
              locked={locked || pending}
              editable={data?.routingEditable ?? true}
            />
          )}
          {data?.capabilities.profileImport.enabled && (
            <button
              type="button"
              className="profile-toolbar-button profile-import-button"
              disabled={pending}
              onClick={() => void onAction('import')}
            >
              <Plus size={16} aria-hidden="true" />
              {cn ? '导入' : 'Import'}
            </button>
          )}
          {data?.edition !== 'employee' && (
            <button
              type="button"
              className="profile-toolbar-button"
              disabled={!data || pending}
              onClick={() => setOpen(true)}
              aria-haspopup="dialog"
            >
              <Settings2 size={16} aria-hidden="true" />
              {cn ? '配置管理' : 'Manage profiles'}
            </button>
          )}
        </div>
      </div>
      {selected && (selected.description || selected.error) && (
        <div className="profile-description">
          {selected.description && <p title={selected.description}>{selected.description}</p>}
          {selected.error && <p role="alert">{selected.error}</p>}
        </div>
      )}
      <dialog
        ref={dialog}
        className="profile-dialog"
        onCancel={close}
        aria-labelledby="profiles-title"
      >
        <div className="profile-picker-row">
          <Settings2 size={21} color="var(--primary)" aria-hidden="true" />
          <h2 id="profiles-title">{cn ? '管理连接配置' : 'Manage profiles'}</h2>
          <button
            className="dialog-close"
            disabled={pending}
            aria-label={cn ? '关闭' : 'Close'}
            onClick={close}
          >
            <X size={18} />
          </button>
        </div>
        {data?.profiles.map((profile) => (
          <div className="profile-item" key={profile.id}>
            <strong>
              {profile.displayName}
              {profile.id === selected?.id && (
                <span className="selected-tag">{cn ? '当前选择' : 'Selected'}</span>
              )}
            </strong>
            <span className="profile-description">
              {profile.source === 'builtin'
                ? cn
                  ? '内置，只读'
                  : 'Built-in, read-only'
                : cn
                  ? '导入配置'
                  : 'Imported profile'}
            </span>
            {profile.error && <p role="alert">{profile.error}</p>}
            {profile.source === 'imported' &&
              (operation?.id === profile.id ? (
                <form
                  onSubmit={(event) => {
                    event.preventDefault();
                    void submit();
                  }}
                >
                  {operation.action === 'delete' && (
                    <p>
                      {cn
                        ? '删除此配置及保存的凭据？'
                        : 'Delete this profile and its saved credentials?'}
                    </p>
                  )}
                  <div className="profile-picker-row">
                    {operation.action === 'rename' && (
                      <input
                        autoFocus
                        disabled={pending}
                        aria-label={cn ? '配置名称' : 'Profile name'}
                        value={name}
                        maxLength={100}
                        onChange={(event) => {
                          setName(event.target.value);
                          setError('');
                        }}
                      />
                    )}
                    <button type="button" disabled={pending} onClick={reset}>
                      {cn ? '取消' : 'Cancel'}
                    </button>
                    <button
                      className={operation.action === 'rename' ? 'save' : 'danger'}
                      disabled={
                        pending || locked || (operation.action === 'rename' && !name.trim())
                      }
                      type="submit"
                    >
                      {operation.action === 'rename'
                        ? cn
                          ? '保存'
                          : 'Save'
                        : cn
                          ? '确认删除'
                          : 'Delete'}
                    </button>
                  </div>
                  {error && <p role="alert">{error}</p>}
                </form>
              ) : (
                <div className="profile-picker-row">
                  <button
                    disabled={pending || locked || !!operation}
                    onClick={() => {
                      setName(profile.displayName);
                      setOperation({ id: profile.id, action: 'rename' });
                    }}
                  >
                    {cn ? '重命名' : 'Rename'}
                  </button>
                  <button
                    className="danger"
                    disabled={pending || locked || !!operation}
                    onClick={() => setOperation({ id: profile.id, action: 'delete' })}
                  >
                    {cn ? '删除' : 'Delete'}
                  </button>
                </div>
              ))}
          </div>
        ))}
        {locked && (
          <p>
            {cn
              ? '断开连接后可以切换或修改配置。'
              : 'Disconnect before switching or editing profiles.'}
          </p>
        )}
      </dialog>
    </section>
  );
}
