// Every user-facing string lives here AND in tr.ts (the Messages type makes a
// missing key a build error). Shared keys use Kutup's names for the ui/ components.
export const en = {
  brand: { name: 'Kutup', app: 'Home' },
  common: {
    breadcrumb: 'Breadcrumb',
    cancel: 'Cancel',
    close: 'Close',
    loading: 'Loading…',
    hidePassword: 'Hide password',
    showPassword: 'Show password',
    switchLanguage: 'Switch language',
    typeToConfirm: 'Type {{phrase}} to confirm',
  },
  shell: {
    accountMenu: 'Account menu',
    accountSettings: 'Account settings',
    appearance: 'Appearance',
    language: 'Language',
    navigation: 'Main navigation',
    navigationDescription: 'Sections of this app',
    openNavigation: 'Open navigation',
    signOut: 'Sign out',
  },
  theme: { light: 'Light theme', dark: 'Dark theme', system: 'Match system theme' },
  dash: {
    all: 'All services',
    updated: 'Updated {{time}}',
    search: 'Search services',
    searchPlaceholder: 'Search services  /',
    unavailable: 'Dashboard unavailable',
    noMatch: 'No match',
    noMatchDescription: 'Nothing matches “{{q}}”.',
    countUp: '{{count}} up',
    countDown: '{{count}} down',
    countOff: '{{count}} off',
    state: { up: 'up', down: 'down', off: 'off', pending: '…' },
    notChecked: 'not checked yet',
    checked: 'checked {{age}}',
    never: 'never',
    secondsAgo: '{{n}}s ago',
    minutesAgo: '{{n}}m ago',
    hoursAgo: '{{n}}h ago',
    noData: '{{time}}: no data',
    hourUp: '{{time}}: {{percent}}% up',
  },
  // One entry per code a check can report (Finding::new in src/checker.rs); a test there
  // checks this list against the server source. Lower case: they follow a service's state.
  checks: {
    http_status: 'HTTP {{status}}',
    port_open: 'port open',
    timeout: 'timeout',
    connection_refused: 'connection refused',
    host_unreachable: 'host unreachable',
    network_unreachable: 'network unreachable',
    connection_failed: 'connection failed',
    tls_certificate: 'TLS certificate error',
    request_failed: 'request failed',
    not_checked: 'not checked',
  },
}

type Widen<T> = { [K in keyof T]: T[K] extends string ? string : Widen<T[K]> }
export type Messages = Widen<typeof en>
