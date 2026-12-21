import { Channel, invoke } from '@tauri-apps/api/core'
export type Target = 'A'|'B'|'X'|'Y'|'LB'|'RB'|'LS'|'RS'
export interface Preferences {
  enabled: boolean
  fast: boolean // throughput mode
  tray: boolean // close to tray
  byLetter: boolean
  deadzone: number
  extra: [Target|null, Target|null, Target|null] // GL GR C
}
export interface Snapshot {
  prefs: Preferences
  radio: 'available'|'off'|'error'|'unknown'
  link: 'idle'|'scanning'|'choosing'|'connecting'|'online'|'interrupted'|'reconnecting'|'error'
  hint: string
  candidates: {suffix:string, rssi:number}[]
  buttons: number // physical bitmask with 80ms edge hold
  sticks: [number,number,number,number] // mapped signed i16 positive up
  battery:number|null
  charging:boolean
  haptics:boolean
  grip:0|1|null
  hz:number|null
  metrics:string
  output:'disabled'|'waiting'|'missing'|'starting'|'ready'|'failed'
  outputHint:string
  p95:number|null
  notice:string // tray notice or config warnings
  readOnly:boolean // disable preference controls for unknown future config
}
export type Action = 'grip'|'check'|'scan'|'choose'|'disconnect'|'retry'|'export'|'dismiss'|'settings'
export const act = (action:Action, index?:number) => invoke<void>('action',{action,index}) // choose is zero based. settings opens Windows Bluetooth
export const save = (prefs:Preferences) => invoke<void>('save',{prefs})
export async function subscribe(onState:(snapshot:Snapshot)=>void) {
  const channel = new Channel<Snapshot>()
  channel.onmessage = s => { try { onState(s) } finally { void invoke('ack') } }
  await invoke('subscribe',{channel})
}

export type ComponentId = 'viiper' | 'usbip'
export const components = () => invoke<Record<ComponentId, boolean>>('components')
export const installComponent = (component: ComponentId) =>
  invoke<string>('install_component', { component })
