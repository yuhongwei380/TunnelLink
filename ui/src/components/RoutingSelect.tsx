import { Dropdown } from './Dropdown';
import type { LucideIcon } from 'lucide-react';
type Props<T extends string> = {
  label: string;
  options: Record<T, string>;
  icons: Record<T, LucideIcon>;
  hints: Record<T, string>;
  value: T;
  disabled?: boolean;
  onChange: (value: T) => void;
};

export function RoutingSelect<T extends string>({
  label,
  options,
  icons,
  hints,
  value,
  disabled,
  onChange,
}: Props<T>) {
  return (
    <div className="routing-select">
      <span>{label}</span>
      <Dropdown
        label={label}
        value={value}
        onChange={onChange}
        disabled={disabled}
        options={(Object.keys(options) as T[]).map((key) => ({
          value: key,
          label: options[key],
          icon: icons[key],
          hint: hints[key],
        }))}
      />
    </div>
  );
}
