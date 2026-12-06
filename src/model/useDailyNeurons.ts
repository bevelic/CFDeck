import { useCallback, useEffect, useState } from 'react'
import { useProviderQuery } from './useProviderQuery'
import { localNeuronStore, neuronSnapshot, utcDay, workerAiApi } from './workersAi'

export function useDailyNeurons(profileId?: string) {
  const [day, setDay] = useState(utcDay)
  useEffect(() => {
    const interval = window.setInterval(() => setDay(utcDay()), 30000)
    return () => window.clearInterval(interval)
  }, [])
  const run = useCallback(() => workerAiApi.neurons(profileId ?? ''), [profileId])
  const { data, refresh } = useProviderQuery(profileId ? run : undefined, day)
  const automatic = data && typeof data === 'object' && data.day === day ? data.count ?? undefined : undefined
  const manual = profileId ? neuronSnapshot(localNeuronStore(), profileId, day) : undefined
  return { used: automatic ?? manual, automatic, day, setDay, refresh,
    loading: Boolean(profileId) && data === undefined, error: typeof data === 'string' ? data : undefined }
}
