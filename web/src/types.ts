export interface ServiceInfo {
  key: string
  name: string
  desc: string | null
  url: string | null
  host: string | null
  checked: boolean
  optional: boolean
}

export interface Group {
  name: string
  services: ServiceInfo[]
}

export interface ServicesResponse {
  title: string
  groups: Group[]
}

export type State = 'up' | 'down' | 'off' | 'pending'

export interface ServiceStatus {
  state: State
  latency_ms: number | null
  checked_at: number | null
  detail: string | null
  uptime_24h: number | null
  hourly: (number | null)[]
}

export interface StatusResponse {
  generated_at: number
  services: Record<string, ServiceStatus>
}
