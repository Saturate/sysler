import { useCallback, useEffect, useRef, useState } from 'react'

interface Draft<Value> {
  readonly draft: Value | undefined
  readonly change: (draft: Value) => void
  readonly finish: () => void
  readonly drop: () => void
}

export function useDraft<Value>(save: (draft: Value) => void): Draft<Value> {
  const [draft, setDraft] = useState<Value>()
  const latest = useRef({ draft, save })
  useEffect(() => {
    latest.current = { draft, save }
  }, [draft, save])

  const drop = useCallback(() => {
    latest.current = { ...latest.current, draft: undefined }
    setDraft(undefined)
  }, [])

  const finish = useCallback(() => {
    const { draft: written, save: keep } = latest.current
    drop()
    if (written !== undefined) keep(written)
  }, [drop])

  useEffect(() => {
    const onHidden = () => {
      if (document.visibilityState === 'hidden') finish()
    }
    document.addEventListener('visibilitychange', onHidden)
    return () => {
      document.removeEventListener('visibilitychange', onHidden)
      finish()
    }
  }, [finish])

  return { draft, change: setDraft, finish, drop }
}
