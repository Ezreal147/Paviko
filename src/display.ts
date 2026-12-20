import type { Preferences, Snapshot } from './bridge'

export const linkLabels = {
  idle: '未连接',
  scanning: '搜索中',
  choosing: '请选择手柄',
  connecting: '连接中',
  online: '蓝牙输入正常',
  interrupted: '输入中断',
  reconnecting: '正在重连',
  error: '连接失败',
}
export const outputLabels = {
  disabled: '已关闭',
  waiting: '等待输入',
  missing: '缺少组件',
  starting: '正在启动',
  ready: '已就绪',
  failed: '输出异常',
}
export const radioLabels = { available: '可用', off: '已关闭', unknown: '未检查', error: '不可用' }
export const extras = ['GL', 'GR', 'C'] as const
export const targets = ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LS', 'RS'] as const
export const face = ['A', 'B', 'X', 'Y'] as const
const swap = { A: 'B', B: 'A', X: 'Y', Y: 'X' }
export function mapped(key: (typeof face)[number], prefs: Preferences) {
  return prefs.byLetter ? key : swap[key]
}

// Physical bit order matches ns2-core. Display labels only, Rust owns the actual mapping.
export const keys = [
  'B',
  'A',
  'Y',
  'X',
  'R',
  'ZR',
  '+',
  'RS',
  '↓',
  '→',
  '←',
  '↑',
  'L',
  'ZL',
  '−',
  'LS',
  'HOME',
  '截图',
  'GR',
  'GL',
  'C',
] as const
const standard = {
  R: 'RB',
  ZR: 'RT',
  '+': 'Start',
  RS: 'RS',
  '↓': '↓',
  '→': '→',
  '←': '←',
  '↑': '↑',
  L: 'LB',
  ZL: 'LT',
  '−': 'Back',
  LS: 'LS',
  HOME: null,
  截图: null,
}

function destination(key: (typeof keys)[number], prefs: Preferences) {
  switch (key) {
    case 'A':
    case 'B':
    case 'X':
    case 'Y':
      return mapped(key, prefs)
    case 'GL':
    case 'GR':
    case 'C':
      return prefs.extra[extras.indexOf(key)]
    default:
      return standard[key]
  }
}

export function eventText(s: Snapshot) {
  if (s.link !== 'online') return '等待连接'
  const prefix = s.output === 'ready' ? '' : '仅输入 · '
  const held = keys.flatMap((key, i) => {
    if (!(s.buttons & (1 << i))) return []
    const dest = destination(key, s.prefs)
    return ['实体 ' + key + ' → ' + (dest ? 'Xbox ' + dest : '未映射')]
  })
  return prefix + (held.join('　') || '按下按键或移动摇杆')
}
