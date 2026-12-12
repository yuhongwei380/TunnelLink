import { Dropdown } from './Dropdown';
import { Network, FileInput, AlertCircle } from 'lucide-react';
import type { VpnProfile } from '../types';

type Props = {
  profiles: VpnProfile[];
  selectedId: string | null;
  disabled: boolean;
  locale: 'zh' | 'en';
  onSelect: (id: string) => void;
};

export function ProfileSelect({ profiles, selectedId, disabled, locale, onSelect }: Props) {
  const cn = locale === 'zh';

  return (
    <div className="profile-select">
      <Dropdown
        label={cn ? '连接配置' : 'Connection profile'}
        value={selectedId}
        onChange={onSelect}
        disabled={disabled}
        placeholder={cn ? '请选择或导入配置' : 'Select or import a profile'}
        options={profiles.map((p) => ({
          value: p.id,
          label: p.displayName,
          disabled: !!p.error,
          icon: p.error ? AlertCircle : p.source === 'builtin' ? Network : FileInput,
          hint: p.error
            ? cn
              ? '配置不可用，请检查或重新导入'
              : 'Unavailable — check or reimport'
            : p.source === 'builtin'
              ? cn
                ? '内置配置'
                : 'Built-in profile'
              : cn
                ? '已导入'
                : 'Imported profile',
        }))}
      />
    </div>
  );
}
