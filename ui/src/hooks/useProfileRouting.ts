import { useEffect, useState } from 'react';
import type { RoutingPolicy, VpnProfile } from '../types';

export function needsLocation(policy?: RoutingPolicy) {
  return policy?.mode === 'smart' && policy.location === 'auto' && !policy.regionUrl.trim();
}

export function useProfileRouting(profile?: VpnProfile) {
  const [open, setOpen] = useState(false);
  const id = profile?.id,
    revision = profile?.revision;
  const [saved, setSaved] = useState<{ id: string; revision: string; policy: RoutingPolicy }>();
  const policy = saved && saved.id === id && saved.revision === revision ? saved.policy : undefined;
  const enabled = !!id && !!revision && !profile?.error && !!window.vpn?.routingPolicy;
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setOpen(false);
    setFailed(false);
    setSaved(undefined);
    if (!enabled || !id || !revision) return;
    let disposed = false;
    void window
      .vpn!.routingPolicy(id, revision)
      .then((value) => {
        if (!disposed) setSaved({ id, revision, policy: value });
      })
      .catch(() => {
        if (!disposed) setFailed(true);
      });
    return () => {
      disposed = true;
    };
  }, [id, revision, enabled]);
  return {
    open,
    setOpen,
    policy,
    loading: enabled && !policy && !failed,
    onSaved: (value: RoutingPolicy) => {
      if (id && revision) setSaved({ id, revision, policy: value });
    },
    requireLocation: () => {
      if (!needsLocation(policy)) return false;
      setOpen(true);
      return true;
    },
  };
}
export type ProfileRouting = ReturnType<typeof useProfileRouting>;
