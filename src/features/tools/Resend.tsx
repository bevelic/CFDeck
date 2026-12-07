import { useCallback, useEffect, useState } from 'react'
import { Mail, RotateCcw } from 'lucide-react'
import { useLanguage } from '../../components/Language'
import { Button } from '../../components/ui/button'
import { useProviderQuery } from '../../model/useProviderQuery'
import { errorText, type Profile } from '../../model/live'
import { demoResend, resendApi, type MailInput, type MessageStatus, type ResendOverview, type ScheduleChange, type SentSummary } from '../../model/resend'

type Workspace = {profile: Profile; onSettings: () => void} | {demo: SentSummary[]; onDemoSend: (summary: SentSummary) => void}
const retryWindowMs = 23 * 60 * 60 * 1000
const testSubject = 'CFDeck test message'
const testMessage = 'This is a test message from CFDeck.'
const thirtyDaysMs = 30 * 24 * 60 * 60 * 1000
function futureTime(value:string) {
  const at=new Date(value)
  const wait=at.getTime()-Date.now()
  return wait>0 && wait<=thirtyDaysMs ? at.toISOString() : undefined
}

export function Resend(workspace: Workspace) {
  const {t, language} = useLanguage()
  const profile = 'profile' in workspace ? workspace.profile : undefined
  const sender = profile?.credentials.find(item => item.provider === 'resend')
  const schedule = profile?.credentials.find(item => item.provider === 'resend_schedule')
  const observe = !!schedule || (profile?.credentials.some(item => item.provider === 'resend_observe') ?? false)
  const canSend = !profile || sender?.allowWrites === true
  const [report, setReport] = useState<{key: string; data: ResendOverview | string}>()
  const [logCursors, setLogCursors] = useState<string[]>([])
  const [mailCursors, setMailCursors] = useState<string[]>([])
  const [revision, setRevision] = useState(0)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [selected,setSelected] = useState('')
  const [accepted, setAccepted] = useState<{id:string;scheduledAt?:string}>()
  const [updatedStatus,setUpdatedStatus] = useState<MessageStatus>()
  const [pending, setPending] = useState<{input: MailInput; created: number; tried: boolean; uncertain: boolean}>()
  const id = profile?.id
  const statusLoad = useCallback(()=>resendApi.status(id!,selected),[id,selected])
  const statusQuery = useProviderQuery(id && observe && selected ? statusLoad : undefined)
  const logCursor = logCursors[logCursors.length-1]
  const mailCursor = mailCursors[mailCursors.length-1]
  const key = JSON.stringify([id, logCursor, mailCursor, revision])

  useEffect(() => {
    if (!id || !observe) return
    let current = true
    void resendApi.overview(id,logCursor,mailCursor).then(
      data => { if (current) setReport({key,data}) },
      problem => { if (current) setReport({key,data:errorText(problem)}) },
    )
    return () => { current = false }
  }, [id,key,logCursor,mailCursor,observe])

  function refresh() {
    setSelected('');setUpdatedStatus(undefined);setLogCursors([]); setMailCursors([]); setRevision(value => value+1)
  }

  async function send() {
    if (!pending || busy || !canSend) return
    if (Date.now() - pending.created > retryWindowMs) {
      setError('This request has expired. Check Resend before preparing a new message.')
      return
    }
    const {input} = pending
    setBusy(true); setError(''); setAccepted(undefined)
    try {
      const result = 'demo' in workspace ? {id: input.requestId} : await resendApi.send(workspace.profile.id,input)
      if ('demo' in workspace) workspace.onDemoSend({id:result.id,createdAt:new Date().toISOString(),lastEvent:input.scheduledAt?'scheduled':'accepted',recipientCount:1})
      setAccepted({id:result.id,scheduledAt:input.scheduledAt})
      setPending(undefined)
      refresh()
    } catch (problem) {
      const kind = typeof problem === 'object' && problem && 'kind' in problem ? String(problem.kind) : 'response'
      const uncertain = pending.uncertain || ['network','timeout','response','response_size','upstream','unknown_outcome','conflict'].includes(kind)
      setPending({...pending,tried:true,uncertain})
      setError(uncertain ? 'Resend did not confirm this message. Retry the same request.' : errorText(problem))
    } finally { setBusy(false) }
  }

  const data = 'demo' in workspace ? demoResend(workspace.demo) : report?.key === key ? report.data : undefined
  const date = (value: string) => {
    const millis = Date.parse(value.replace(' ', 'T').replace(/\+00$/, 'Z'))
    return Number.isNaN(millis) ? t('Unknown') : new Intl.DateTimeFormat(language,{dateStyle:'medium',timeStyle:'short'}).format(millis)
  }
  const number = (value: number) => value.toLocaleString(language)

  return <section className="panel stack">
    <div className="panel-head"><h2>Resend</h2>{!profile && <span className="eyebrow">{t('SYNTHETIC')}</span>}</div>
    {(!sender || !observe) && 'profile' in workspace && <div className="actions">
      <p className="muted">{t('Configure separate credentials for sending and for usage and logs.')}</p>
      <Button onClick={workspace.onSettings}>{t('Profile settings')}</Button>
    </div>}
    {sender && !canSend && <p className="muted">{t('Enable confirmed writes for this credential in settings.')}</p>}
    {canSend && <>
      <h3>{t('Send a test email or alert')}</h3>
      <form className="settings-form" onSubmit={event => {
        event.preventDefault()
        if (pending || busy) return
        const data = new FormData(event.currentTarget)
        const field = (name: string) => String(data.get(name) ?? '').trim()
        setError(''); setAccepted(undefined)
        const planned=field('schedule')
        const scheduledAt=planned?futureTime(planned):undefined
        if (planned && !scheduledAt) {setError('Choose a future time within the next 30 days.');return}
        setPending({created:Date.now(),tried:false,uncertain:false,input:{
          from:field('from'),to:field('to'),subject:field('subject'),text:field('text'),requestId:crypto.randomUUID(),scheduledAt,
        }})
      }}>
        <label>{t('From')}<input type="email" name="from" maxLength={254} required disabled={!!pending} defaultValue={!profile ? 'alerts@harbor.example' : sender?.resource ? `alerts@${sender.resource}` : ''}/></label>
        <label>{t('To')}<input type="email" name="to" maxLength={254} required disabled={!!pending} defaultValue={!profile ? 'inbox@example.net' : ''}/></label>
        <label>{t('Subject')}<input name="subject" maxLength={125} required disabled={!!pending} defaultValue={t(testSubject)}/></label>
        <label>{t('Plain text message')}<textarea name="text" rows={3} maxLength={2000} required disabled={!!pending} defaultValue={t(testMessage)}/></label>
        <label>{t('Schedule for later (optional, local time)')}<input type="datetime-local" name="schedule" disabled={!!pending}/></label>
        <Button variant="default" type="submit" disabled={busy || !!pending}>{t('Review message')}</Button>
      </form>
      {pending && <div className="notice">
        <span>{t('Send to {recipient} from {sender}?',{recipient:pending.input.to,sender:pending.input.from})}</span>
        {pending.input.scheduledAt && <p>{t('Scheduled for {date}',{date:date(pending.input.scheduledAt)})}</p>}
        <Button variant="default" disabled={busy} onClick={() => void send()}>{t(busy ? 'Sending…' : pending.tried ? 'Retry same message' : pending.input.scheduledAt ? 'Schedule email' : 'Send email')}</Button>
        <Button disabled={busy} onClick={() => {setPending(undefined); setError(pending.uncertain ? 'Check Resend before sending this message again.' : '')}}>{t(pending.uncertain ? 'Close unconfirmed request' : 'Cancel')}</Button>
      </div>}
      {error && <p role="alert">{t(error)}</p>}
      {accepted && <p role="status">{t(profile ? 'Resend accepted message {id}. Delivery is not confirmed.' : 'Simulated message {id}. No email was sent.',{id:accepted.id})}
        {accepted.scheduledAt && <> · {t('Scheduled for {date}',{date:date(accepted.scheduledAt)})}</>}</p>}
    </>}
    {(observe || !profile) && <div className="stack">
      <div className="panel-head"><h3>{t('Email usage and logs')}</h3><Button onClick={refresh}><RotateCcw size={15}/>{t('Refresh')}</Button></div>
      {!data ? <p aria-busy="true">{t('Loading Resend usage and logs…')}</p> : typeof data === 'string' ? <p role="alert">{t(data)}</p> : <>
        {'Ok' in data.usage ? (['daily','monthly'] as const).map(period => {
          const entry = 'Ok' in data.usage ? data.usage.Ok[period] : undefined
          return entry && <div className="record" key={period}><span className="record-name">
            <strong>{t(period === 'daily' ? 'Rolling 24 hours' : 'Calendar month')}</strong>
            <small>{t('{sent} sent · {received} received',{sent:number(entry.sent),received:number(entry.received)})}
              {entry.resetsAt && ` · ${t('Resets {date}',{date:date(entry.resetsAt)})}`}</small>
          </span><span className="tag">{entry.limit === null ? t('{used} used · no cap reported',{used:number(entry.used)})
              : `${number(entry.used)} / ${number(entry.limit)}`}</span></div>
        }) : <p role="alert">{t(data.usage.Err.message)}</p>}
        <h3>{t('Sent messages')}</h3>
        {'Ok' in data.sent ? <>
          {data.sent.Ok.items.map(item => <div key={item.id}><div className="record"><Mail size={15}/><span className="record-name">
            <strong>{item.id}</strong><small>{date(item.createdAt)} · {t('{count} recipient(s)',{count:item.recipientCount})}</small>
          </span><span className="tag">{t((updatedStatus?.id===item.id ? updatedStatus.lastEvent : item.lastEvent) ?? 'Unknown')}</span>
            {id && <Button aria-expanded={selected===item.id} onClick={()=>setSelected(current=>current === item.id ? '' : item.id)}>{t('Check message status')}</Button>}
          </div>
          {selected === item.id && <div className="notice">
            {!statusQuery.data ? <p aria-busy="true">{t('Checking Resend…')}</p> : typeof statusQuery.data === 'string'
              ? <p role="alert">{t(statusQuery.data)}</p>
              : <p>{t('Status')}: {t(statusQuery.data.lastEvent ?? 'Unknown')} · {date(statusQuery.data.createdAt)}
                {statusQuery.data.scheduledAt && <> · {t('Scheduled for {date}',{date:date(statusQuery.data.scheduledAt)})}</>}</p>}
            <Button onClick={statusQuery.refresh}>{t('Refresh')}</Button>
            {id && <ScheduleControls key={item.id} id={id} message={item.id} canManage={schedule?.allowWrites===true}
              status={typeof statusQuery.data==='object'?statusQuery.data:undefined} date={date}
              onDone={status=>{if(status)setUpdatedStatus(status);statusQuery.refresh()}}/>}
          </div>}
          </div>)}
          {!data.sent.Ok.items.length && <p>{t('No sent messages returned.')}</p>}
          <CursorButtons cursors={mailCursors} cursor={data.sent.Ok.cursor} change={next=>{setSelected('');setMailCursors(next)}}/>
        </> : <p role="alert">{t(data.sent.Err.message)}</p>}
        <h3>{t('API request logs')}</h3>
        {'Ok' in data.logs ? <>
          {data.logs.Ok.items.map(item => <div className="record" key={item.id}><span className="record-name">
            <strong>{item.method} {item.endpoint}</strong><small>{date(item.createdAt)}</small></span><span className="tag">{item.responseStatus}</span></div>)}
          {!data.logs.Ok.items.length && <p>{t('No API logs returned.')}</p>}
          <CursorButtons cursors={logCursors} cursor={data.logs.Ok.cursor} change={setLogCursors}/>
        </> : <p role="alert">{t(data.logs.Err.message)}</p>}
      </>}
    </div>}
  </section>
}

function ScheduleControls({id,message,status,canManage,date,onDone}: {
  id:string;message:string;status?:MessageStatus;canManage:boolean;date:(value:string)=>string;onDone:(status?:MessageStatus)=>void
}) {
  const {t}=useLanguage()
  const [review,setReview]=useState<ScheduleChange>()
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [note,setNote]=useState('')
  const scheduled=status?.lastEvent==='scheduled' ? status.scheduledAt : null
  async function confirm() {
    if (!review || busy || !canManage || scheduled!==review.expected) return
    setBusy(true);setError('');setNote('')
    try {
      const changed=await resendApi.changeSchedule(id,message,review)
      setNote(review.operation==='cancel'?'Scheduled email canceled.':'Scheduled email updated.')
      onDone(changed)
    } catch (problem) {setError(errorText(problem));onDone()}
    finally {setBusy(false);setReview(undefined)}
  }
  return <div className="stack">
    {error && <p role="alert">{t(error)}</p>}
    {note && <p role="status">{t(note)}</p>}
    {scheduled && !canManage && <p className="muted">{t('Enable a Resend schedule management credential to reschedule or cancel this message.')}</p>}
    {scheduled && canManage && <>
      {!review && <>
        <form className="actions" onSubmit={event=>{
          event.preventDefault()
          const time=futureTime(String(new FormData(event.currentTarget).get('next')??''))
          setError('');setNote('')
          if (!time) {setError('Choose a future time within the next 30 days.');return}
          setReview({operation:'reschedule',expected:scheduled,at:time})
        }}>
          <label>{t('New send time (local)')}<input type="datetime-local" name="next" required/></label>
          <Button type="submit">{t('Review new send time')}</Button>
        </form>
        <Button variant="danger" onClick={()=>{setError('');setNote('');setReview({operation:'cancel',expected:scheduled})}}>{t('Cancel scheduled email')}</Button>
      </>}
      {review && <div className="notice stack">
        <p>{review.operation==='cancel' ? t('Cancel the email scheduled for {date}?',{date:date(review.expected)})
          : t('Change send time from {previous} to {next}?',{previous:date(review.expected),next:date(review.at)})}</p>
        {scheduled!==review.expected && <p role="alert">{t('The message schedule changed or the new time is unchanged. Refresh the message status.')}</p>}
        <div className="actions">
          <Button variant={review.operation==='cancel'?'danger':'default'} disabled={busy||scheduled!==review.expected} onClick={()=>void confirm()}>{t(review.operation==='cancel'?'Confirm cancellation':'Confirm new send time')}</Button>
          <Button disabled={busy} onClick={()=>setReview(undefined)}>{t('Back')}</Button>
        </div>
      </div>}
    </>}
  </div>
}

function CursorButtons({cursors,cursor,change}: {cursors:string[]; cursor:string|null; change:(next:string[]) => void}) {
  const {t} = useLanguage()
  if (!cursor && !cursors.length) return null
  return <div className="actions list-pages">
    <Button disabled={!cursors.length} onClick={() => change(cursors.slice(0,-1))}>{t('Previous')}</Button>
    <span>{t('Page {page}',{page:cursors.length+1})}</span>
    <Button disabled={!cursor || cursors.includes(cursor)} onClick={() => {if(cursor) change([...cursors,cursor])}}>{t('Next')}</Button>
  </div>
}
