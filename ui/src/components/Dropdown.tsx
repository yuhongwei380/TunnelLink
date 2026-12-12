import { useId, useLayoutEffect, useRef, useState } from 'react';
import { Check, ChevronDown, type LucideIcon } from 'lucide-react';

type Choice<T> = { value: T; label: string; hint?: string; icon?: LucideIcon; disabled?: boolean };
type Props<T> = {
  label: string;
  options: Choice<T>[];
  value: T | null;
  placeholder?: string;
  disabled?: boolean;
  compact?: boolean;
  onChange: (value: T) => void;
};

export function Dropdown<T extends string | number>({
  label,
  options,
  value,
  placeholder,
  disabled,
  compact,
  onChange,
}: Props<T>) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [cursor, setCursor] = useState<T | null>(null);
  const selected = options.find((o) => o.value === value);
  const Icon = selected?.icon;
  const enabled = options.filter((o) => !o.disabled);
  const active = enabled.find((o) => o.value === cursor) ?? enabled[0];
  const open = cursor !== null && !disabled && !!options.length;
  const optionId = (v: T) => id + '-' + v;
  function show() {
    setCursor(
      (selected && !selected.disabled ? selected : (enabled[0] ?? options[0]))?.value ?? null,
    );
  }
  function choose(item: Choice<T>) {
    if (item.disabled) return;
    setCursor(null);
    trigger.current?.focus({ preventScroll: true });
    if (item.value !== value) onChange(item.value);
  }
  useLayoutEffect(() => {
    if (!open) {
      setCursor(null);
      return;
    }
    const button = trigger.current!,
      menu = list.current!;
    // Keep the list inside the modal for focus and accessibility. The top layer
    // lets it extend past scrollable panels without moving their contents.
    menu.showPopover?.();
    function place() {
      const r = button.getBoundingClientRect();
      const gap = 6,
        edge = 10;
      const width = Math.min(innerWidth - 2 * edge, Math.max(r.width, compact ? 166 : 268));
      const below = innerHeight - r.bottom - gap - edge,
        above = r.top - gap - edge;
      menu.style.width = width + 'px';
      const up = below < Math.min(menu.scrollHeight + 2, 324) && above > below;
      menu.style.maxHeight = Math.min(324, Math.max(0, up ? above : below)) + 'px';
      menu.style.left = Math.max(edge, Math.min(r.left, innerWidth - width - edge)) + 'px';
      menu.style.top = (up ? r.top - gap - menu.offsetHeight : r.bottom + gap) + 'px';
    }
    const outside = (e: Event) => {
      if (!button.contains(e.target as Node) && !menu.contains(e.target as Node)) setCursor(null);
    };
    const dialog = button.closest('dialog');
    const close = () => setCursor(null);
    place();
    const observer = new ResizeObserver(place);
    observer.observe(button);
    observer.observe(menu);
    dialog?.addEventListener('close', close);
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('scroll', outside, true);
    window.addEventListener('resize', place);
    return () => {
      observer.disconnect();
      dialog?.removeEventListener('close', close);
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('scroll', outside, true);
      window.removeEventListener('resize', place);
      menu.hidePopover?.();
    };
  }, [open, compact]);
  useLayoutEffect(() => {
    if (!open || !active || !list.current) return;
    const menu = list.current,
      item = document.getElementById(optionId(active.value));
    if (!item) return;
    if (item.offsetTop < menu.scrollTop) menu.scrollTop = item.offsetTop - 5;
    else if (item.offsetTop + item.offsetHeight > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = item.offsetTop + item.offsetHeight - menu.clientHeight + 5;
  }, [open, active?.value]);
  return (
    <>
      <button
        type="button"
        ref={trigger}
        className={compact ? 'choice-trigger logs-range-button' : 'choice-trigger'}
        role="combobox"
        aria-label={label}
        title={compact ? label : selected?.label}
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-controls={open ? id : undefined}
        aria-activedescendant={open && active ? optionId(active.value) : undefined}
        disabled={disabled || !options.length}
        onBlur={() => setCursor(null)}
        onClick={(e) => {
          e.currentTarget.focus({ preventScroll: true });
          if (open) setCursor(null);
          else show();
        }}
        onKeyDown={(e) => {
          if (e.key === 'Tab') {
            setCursor(null);
            return;
          }
          if (e.key === 'Escape' && open) {
            e.preventDefault();
            e.stopPropagation();
            setCursor(null);
            return;
          }
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            if (!open) show();
            else if (active) choose(active);
            return;
          }
          if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key) || !active) return;
          e.preventDefault();
          if (e.key === 'Home') setCursor(enabled[0].value);
          else if (e.key === 'End') setCursor(enabled[enabled.length - 1].value);
          else if (!open) show();
          else
            setCursor(
              enabled[
                (enabled.indexOf(active) + (e.key === 'ArrowUp' ? -1 : 1) + enabled.length) %
                  enabled.length
              ].value,
            );
        }}
      >
        {Icon && !compact && <Icon size={17} aria-hidden />}
        <span>{selected?.label ?? placeholder}</span>
        <ChevronDown className="choice-chevron" size={compact ? 14 : 16} aria-hidden />
      </button>
      {open && (
        <div
          ref={list}
          id={id}
          popover="manual"
          className="choice-list"
          role="listbox"
          aria-label={label}
        >
          {options.map((item) => {
            const ItemIcon = item.icon;
            return (
              <div
                key={item.value}
                id={optionId(item.value)}
                role="option"
                aria-selected={item.value === value}
                aria-disabled={item.disabled}
                className={active === item ? 'choice-row is-active' : 'choice-row'}
                onMouseDown={(e) => e.preventDefault()}
                onPointerMove={(e) => {
                  if (!item.disabled && e.pointerType === 'mouse') setCursor(item.value);
                }}
                onClick={() => choose(item)}
              >
                {ItemIcon && (
                  <span className="choice-icon">
                    <ItemIcon size={16} aria-hidden />
                  </span>
                )}
                <span className="choice-copy">
                  <span title={item.label}>{item.label}</span>
                  {item.hint && <small>{item.hint}</small>}
                </span>
                {item.value === value && <Check size={16} strokeWidth={2.5} aria-hidden />}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
