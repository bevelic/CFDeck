import { invoke } from '@tauri-apps/api/core'

export type MailInput = {from: string; to: string; subject: string; text: string; requestId: string; scheduledAt?:string}
export type SentSummary = {id: string; createdAt: string; lastEvent: string | null; recipientCount: number}
export type MessageStatus = {id:string;createdAt:string;lastEvent:string|null;scheduledAt:string|null}
export type ScheduleChange = {operation:'cancel';expected:string} | {operation:'reschedule';expected:string;at:string}
type UsagePeriod = {used: number; limit: number | null; sent: number; received: number; resetsAt: string | null}
type Log = {id: string; endpoint: string; method: string; responseStatus: number; createdAt: string}
type Result<T> = {Ok: T} | {Err: {message: string}}
type Items<T> = {items: T[]; cursor: string | null}
export type ResendOverview = {
  usage: Result<{daily: UsagePeriod; monthly: UsagePeriod}>
  logs: Result<Items<Log>>
  sent: Result<Items<SentSummary>>
}

export const resendApi = {
  overview: (id: string, logCursor?: string, mailCursor?: string) =>
    invoke<ResendOverview>('resend_observe',{id,logCursor,mailCursor}),
  status: (id:string,message:string) => invoke<MessageStatus>('resend_message_status',{id,message}),
  changeSchedule: (id:string,message:string,change:ScheduleChange) => invoke<MessageStatus>('resend_change_schedule',{id,message,change}),
  send: (id: string, input: MailInput) => invoke<{id: string}>('resend_send',{id,input}),
}

export function demoResend(sent: SentSummary[]): ResendOverview {
  return {
    usage:{Ok:{
      daily:{used:sent.length+8,limit:100,sent:sent.length+7,received:1,resetsAt:null},
      monthly:{used:sent.length+67,limit:3000,sent:sent.length+64,received:3,resetsAt:null},
    }},
    logs:{Ok:{items:[...sent.map(item => ({id:item.id,method:'POST',endpoint:'/emails',responseStatus:200,createdAt:item.createdAt})),{
      id:'demo-log',method:'POST',endpoint:'/emails',responseStatus:200,createdAt:'2026-12-06T09:20:00Z',
    }],cursor:null}},
    sent:{Ok:{items:[...sent,{id:'sample-message',createdAt:'2026-12-06T09:20:00Z',lastEvent:'delivered',recipientCount:1}],cursor:null}},
  }
}
