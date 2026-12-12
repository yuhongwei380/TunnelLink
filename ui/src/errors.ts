import { MESSAGES, type Messages } from './messages';

const AUTHENTICATION_ERROR_PATTERN =
  /AUTH_FAILED|AUTH_REJECT|authentication.*fail|invalid.*(credential|password)|认证失败|身份验证失败/i;

export function isAuthenticationError(message: string): boolean {
  return AUTHENTICATION_ERROR_PATTERN.test(message);
}

export function localizeConnectionError(
  message: string,
  t: Pick<
    Messages,
    | 'authenticationFailed'
    | 'vpnDnsRoute'
    | 'localDnsRoute'
    | 'vpnAdapterWait'
    | 'vpnElevation'
    | 'routeDenied'
    | 'dnsPolicyFailed'
    | 'regionFailed'
  >,
): string {
  if (isAuthenticationError(message)) return t.authenticationFailed;
  for (const key of ['vpnElevation', 'routeDenied', 'dnsPolicyFailed', 'regionFailed'] as const) {
    if (message === MESSAGES.en[key]) return t[key];
  }
  for (const key of ['vpnDnsRoute', 'localDnsRoute', 'vpnAdapterWait'] as const) {
    const prefix = MESSAGES.en[key];
    if (message === prefix || message.startsWith(prefix + ' ('))
      return t[key] + message.slice(prefix.length);
  }
  return message;
}
