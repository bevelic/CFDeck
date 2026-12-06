import { useEffect, useState } from 'react'
import { errorText } from '../../model/live'

export function useNetworkQuery<T>(load: (() => Promise<T>) | undefined) {
  const [revision,setRevision] = useState(0)
  const [result,setResult] = useState<{load:() => Promise<T>;revision:number;data:T|string}>()
  useEffect(() => {
    if (!load) return
    let active = true
    void load().then(
      data => {if (active) setResult({load,revision,data})},
      problem => {if (active) setResult({load,revision,data:errorText(problem)})},
    )
    return () => {active = false}
  },[load,revision])
  return {data:result?.load === load && result?.revision === revision ? result.data : undefined,
    refresh:() => setRevision(value => value+1)}
}
