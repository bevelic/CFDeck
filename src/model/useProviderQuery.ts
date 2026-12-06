import { useEffect, useState } from 'react'
import { errorText } from './live'

export function useProviderQuery<T>(load: (() => Promise<T>) | undefined, queryKey?: string) {
  const [revision,setRevision] = useState(0)
  const [result,setResult] = useState<{load:() => Promise<T>;revision:number;queryKey?:string;data:T|string}>()
  useEffect(() => {
    if (!load) return
    let active = true
    void load().then(
      data => {if (active) setResult({load,revision,queryKey,data})},
      problem => {if (active) setResult({load,revision,queryKey,data:errorText(problem)})},
    )
    return () => {active = false}
  },[load,revision,queryKey])
  return {data:result?.load === load && result?.revision === revision && result.queryKey === queryKey ? result.data : undefined,
    refresh:() => setRevision(value => value+1)}
}
