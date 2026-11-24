import { useCallback, useEffect, useMemo, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { LayoutGrid, Search } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import i18n, { locale } from './i18n'
import { api } from './api'
import type { Group, ServiceInfo, ServiceStatus, ServicesResponse, StatusResponse } from './types'
import { AppShell, SidebarNavLink } from './ui/components/app-shell'
import { Badge } from './ui/components/badge'
import { Card } from './ui/components/card'
import { Input } from './ui/components/input'
import { EmptyState, LoadingPanel } from './ui/components/states'
import { LanguageMenu } from './ui/components/language-menu'
import { ThemeToggle } from './ui/components/theme-toggle'
import { cn } from './ui/lib/cn'

const REFRESH_MS = 30_000

export function App() {
  const { t } = useTranslation()
  const [layout, setLayout] = useState<ServicesResponse | null>(null)
  const [status, setStatus] = useState<StatusResponse | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    api.services().then(
      (l) => {
        setLayout(l)
        document.title = l.title
      },
      (e: unknown) => setError(e instanceof Error ? e.message : 'failed'),
    )
  }, [])

  const refresh = useCallback(() => {
    api.status().then(
      (s) => {
        setStatus(s)
        setError(null)
      },
      (e: unknown) => setError(e instanceof Error ? e.message : 'failed'),
    )
  }, [])

  useEffect(() => {
    refresh()
    const timer = setInterval(() => {
      if (!document.hidden) refresh()
    }, REFRESH_MS)
    const onVisible = () => {
      if (!document.hidden) refresh()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [refresh])

  const counts = useMemo(() => {
    const c = { up: 0, down: 0, off: 0 }
    for (const s of Object.values(status?.services ?? {})) if (s.state !== 'pending') c[s.state]++
    return c
  }, [status])

  return (
    <AppShell
      appName=""
      nav={
        <>
          <SidebarNavLink to="/" end icon={<LayoutGrid />} label={t('dash.all')} />
          {layout?.groups.map((g) => (
            <li key={g.name}>
              <a
                href={`#${anchor(g.name)}`}
                className="flex h-9 items-center gap-3 rounded-md px-3 pl-10 text-sm text-chrome-muted transition-colors hover:bg-chrome-accent/60 hover:text-chrome-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-chrome-active"
              >
                <span className="min-w-0 flex-1 truncate">{g.name}</span>
                <span className="text-xs">{g.services.length}</span>
              </a>
            </li>
          ))}
        </>
      }
      sidebarFooter={
        <p className="px-1 text-xs text-chrome-muted">
          {status ? t('dash.updated', { time: new Date(status.generated_at * 1000).toLocaleTimeString(locale()) }) : t('common.loading')}
        </p>
      }
      headerStart={<SearchBox />}
      headerEnd={
        <div className="flex items-center gap-2">
          <span className="hidden items-center gap-1.5 sm:flex" aria-live="polite">
            <Badge variant="ok">{t('dash.countUp', { count: counts.up })}</Badge>
            {counts.down ? <Badge variant="danger">{t('dash.countDown', { count: counts.down })}</Badge> : null}
            {counts.off ? <Badge variant="neutral">{t('dash.countOff', { count: counts.off })}</Badge> : null}
          </span>
          <ThemeToggle onChrome={false} />
          <LanguageMenu onChrome={false} />
        </div>
      }
    >
      {error && !layout ? (
        <EmptyState title={t('dash.unavailable')} description={error} />
      ) : !layout ? (
        <LoadingPanel label={t('common.loading')} />
      ) : (
        <Dashboard groups={layout.groups} status={status} />
      )}
    </AppShell>
  )
}

function anchor(name: string) {
  return `g-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`
}

/** Filters the cards; the query lives in the URL (?q=). "/" focuses it, Enter opens the first match. */
function SearchBox() {
  const { t } = useTranslation()
  const [params, setParams] = useSearchParams()
  const q = params.get('q') ?? ''

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = document.getElementById('service-search')
      if (e.key === '/' && document.activeElement !== el) {
        e.preventDefault()
        el?.focus()
      }
    }
    document.addEventListener('keydown', onKey)
    return () => document.removeEventListener('keydown', onKey)
  }, [])

  return (
    <label className="relative block max-w-md">
      <span className="sr-only">{t('dash.search')}</span>
      <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
      <Input
        id="service-search"
        type="search"
        value={q}
        placeholder={t('dash.searchPlaceholder')}
        className="h-9 pl-9"
        autoComplete="off"
        onChange={(e) => {
          const next = new URLSearchParams(params)
          if (e.target.value) next.set('q', e.target.value)
          else next.delete('q')
          setParams(next, { replace: true })
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            const first = document.querySelector<HTMLAnchorElement>('a[data-service]')
            if (first) window.open(first.href, '_blank', 'noopener')
          } else if (e.key === 'Escape') {
            setParams(new URLSearchParams(), { replace: true })
            e.currentTarget.blur()
          }
        }}
      />
    </label>
  )
}

function Dashboard({ groups, status }: { groups: Group[]; status: StatusResponse | null }) {
  const { t } = useTranslation()
  const [params] = useSearchParams()
  const q = (params.get('q') ?? '').trim().toLowerCase()

  const shown = groups
    .map((g) => ({
      ...g,
      services: g.services.filter(
        (s) => !q || [s.name, s.desc ?? '', s.host ?? ''].some((v) => v.toLowerCase().includes(q)),
      ),
    }))
    .filter((g) => g.services.length > 0)

  if (shown.length === 0) return <EmptyState title={t('dash.noMatch')} description={t('dash.noMatchDescription', { q })} />

  return (
    <div className="mx-auto max-w-6xl space-y-8">
      {shown.map((g) => (
        <section key={g.name} id={anchor(g.name)} className="scroll-mt-20">
          <h2 className="mb-3 font-display text-sm font-semibold uppercase tracking-wide text-muted-foreground">
            {g.name}
          </h2>
          <ul className="grid gap-3 [grid-template-columns:repeat(auto-fill,minmax(16rem,1fr))]">
            {g.services.map((s) => (
              <li key={s.key}>
                <ServiceCard service={s} status={status?.services[s.key] ?? null} now={status?.generated_at ?? 0} />
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  )
}

const DOT: Record<string, string> = {
  up: 'bg-status-ok',
  down: 'bg-destructive ring-4 ring-destructive/20',
  off: 'bg-muted-foreground/50',
  pending: 'bg-status-warn',
}

function age(secs: number) {
  if (secs < 60) return i18n.t('dash.secondsAgo', { n: secs })
  if (secs < 3600) return i18n.t('dash.minutesAgo', { n: Math.floor(secs / 60) })
  return i18n.t('dash.hoursAgo', { n: Math.floor(secs / 3600) })
}

/** What the last check found, in the reader's language: by code, else the server's English text. */
function finding(status: ServiceStatus): string | null {
  const key = `checks.${status.code}`
  return status.code && i18n.exists(key) ? i18n.t(key, { ...status.params, detail: status.detail }) : status.detail
}

function ServiceCard({ service: s, status, now }: { service: ServiceInfo; status: ServiceStatus | null; now: number }) {
  const { t } = useTranslation()
  const state = s.checked ? (status?.state ?? 'pending') : null
  const title = status
    ? `${finding(status) ?? t('dash.notChecked')} · ${t('dash.checked', { age: status.checked_at ? age(Math.max(0, now - status.checked_at)) : t('dash.never') })}`
    : undefined

  const body = (
    <Card
      className={cn(
        'flex h-full flex-col gap-2 p-4 transition-colors',
        s.url && 'group-hover/card:border-primary group-hover/card:bg-accent/40 group-focus-visible/card:border-primary',
      )}
    >
      <div className="flex items-start gap-3">
        {state ? (
          <span className={cn('mt-1.5 size-2.5 shrink-0 rounded-full', DOT[state])} aria-label={t(`dash.state.${state}`)} />
        ) : (
          <span className="mt-1.5 size-2.5 shrink-0 rounded-full border-2 border-border" aria-hidden />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate font-medium">{s.name}</p>
          {s.desc ? <p className="truncate text-sm text-muted-foreground">{s.desc}</p> : null}
          {s.host ? <p className="truncate font-mono text-xs text-muted-foreground">{s.host}</p> : null}
        </div>
        {state ? (
          <div className="flex shrink-0 flex-col items-end font-mono text-xs text-muted-foreground">
            <span className={cn(state === 'down' && 'text-destructive')}>
              {state === 'up' && status?.latency_ms != null ? `${status.latency_ms} ms` : t(`dash.state.${state}`)}
            </span>
            {status?.uptime_24h != null ? <span>{(status.uptime_24h * 100).toLocaleString(locale(), { maximumFractionDigits: 1 })}%</span> : null}
          </div>
        ) : null}
      </div>
      {state && status?.hourly.length ? <HourlyBars hourly={status.hourly} now={now} optional={s.optional} /> : null}
    </Card>
  )

  return s.url ? (
    <a
      href={s.url}
      target="_blank"
      rel="noopener noreferrer"
      data-service
      title={title}
      className="group/card block h-full rounded-lg outline-none"
    >
      {body}
    </a>
  ) : (
    <div title={title} className="h-full">
      {body}
    </div>
  )
}

/** Last 24 hours, one bar per hour: green all up, amber partly, red (grey if optional) down. */
function HourlyBars({ hourly, now, optional }: { hourly: (number | null)[]; now: number; optional: boolean }) {
  const { t } = useTranslation()
  const firstHour = Math.floor(now / 3600) - (hourly.length - 1)
  return (
    <div className="mt-1 grid h-3.5 gap-0.5 [grid-template-columns:repeat(24,minmax(0,1fr))]" aria-hidden>
      {hourly.map((v, i) => {
        const label = new Date((firstHour + i) * 3600 * 1000).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })
        return (
          <span
            key={i}
            title={v === null ? t('dash.noData', { time: label }) : t('dash.hourUp', { time: label, percent: (v * 100).toFixed(0) })}
            className={cn(
              'rounded-sm',
              v === null
                ? 'bg-muted'
                : v >= 0.999
                  ? 'bg-status-ok'
                  : v > 0
                    ? 'bg-status-warn'
                    : optional
                      ? 'bg-muted-foreground/40'
                      : 'bg-destructive',
            )}
          />
        )
      })}
    </div>
  )
}
