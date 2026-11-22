import type { ServicesResponse, StatusResponse } from './types'

async function get<T>(path: string): Promise<T> {
  const res = await fetch(`/api${path}`, { cache: 'no-store' })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return (await res.json()) as T
}

export const api = {
  services: () => get<ServicesResponse>('/services'),
  status: () => get<StatusResponse>('/status'),
}
