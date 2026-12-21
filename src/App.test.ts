// Only the desktop command boundary is replaced. Render the full client.
import { createPinia } from 'pinia'
import { mount, flushPromises, enableAutoUnmount } from '@vue/test-utils'
import { nextTick } from 'vue'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.vue'
import * as bridge from './bridge'
import type { Snapshot } from './bridge'

vi.mock('./bridge', () => ({ components: vi.fn(), installComponent: vi.fn(), subscribe: vi.fn(), save: vi.fn(), act: vi.fn() }))
enableAutoUnmount(afterEach)

let push: (state: Snapshot) => void
let state: Snapshot
beforeEach(() => {
  vi.resetAllMocks()
  vi.mocked(bridge.components).mockResolvedValue({ viiper: false, usbip: false })
  state = {
    prefs: {
      enabled: true,
      fast: false,
      tray: true,
      byLetter: false,
      deadzone: 8,
      extra: [null, null, null],
    },
    radio: 'available',
    link: 'idle',
    hint: '',
    candidates: [],
    buttons: 0,
    sticks: [0, 0, 0, 0],
    battery: null,
    charging: false,
    haptics: false,
    grip: null,
    hz: null,
    metrics: '',
    output: 'waiting',
    outputHint: '',
    p95: null,
    notice: '',
    readOnly: false,
  }
  vi.mocked(bridge.subscribe).mockImplementation(async (receive) => {
    push = receive
    push(state)
  })
  vi.mocked(bridge.save).mockImplementation(async (prefs) => {
    push((state = { ...state, prefs }))
  })
})

async function open() {
  const ui = mount(App, { global: { plugins: [createPinia()] } })
  await flushPromises()
  async function click(text: string) {
    const button = ui.findAll('button').find((b) => b.text().includes(text))
    expect(button, text).toBeDefined()
    await button!.trigger('click')
    await flushPromises()
  }
  return { ui, click }
}

test('shows SYNC before connection and lets users cancel or select the correct candidate', async () => {
  const { ui, click } = await open()
  expect(ui.text()).toContain('SYNC')
  await click('搜索手柄')
  expect(bridge.act).toHaveBeenCalledWith('scan', undefined)
  push({ ...state, link: 'scanning' })
  await nextTick()
  await click('取消搜索')
  expect(bridge.act).toHaveBeenCalledWith('disconnect', undefined)
  push({
    ...state,
    link: 'choosing',
    candidates: [
      { suffix: '1111', rssi: -30 },
      { suffix: '2222', rssi: -29 },
    ],
  })
  await nextTick()
  await click('2222')
  expect(bridge.act).toHaveBeenCalledWith('choose', 1)
})

test('renders held keys and positive-up sticks then clears stale data after disconnect', async () => {
  Object.assign(state, {
    link: 'online',
    buttons: 1,
    sticks: [0, 32767, 0, 0],
    hz: 66,
    output: 'missing',
    p95: 7.45,
  })
  const { ui } = await open()
  expect(ui.text()).toContain('缺少组件')
  expect(ui.text()).toContain('仅输入')
  expect(ui.text()).toContain('实体 B → Xbox A')
  expect(ui.text()).not.toContain('7.45')
  expect(ui.get('[data-stick="LS"]').attributes('transform')).toMatch(/translate\(0 -\d+/)
  push({ ...state, buttons: 0x1fffff })
  await nextTick()
  expect(ui.findAll('[data-key].lit')).toHaveLength(21)
  push({ ...state, link: 'idle' })
  await nextTick()
  expect(ui.findAll('.lit')).toHaveLength(0)
  expect(ui.text()).not.toContain('实体 B')
  expect(ui.text()).not.toContain('66 Hz')
})

test('release pages contain no development controls or raw diagnostics', async () => {
  const { ui, click } = await open()
  const check = () => expect(ui.text()).not.toMatch(/测试|实验|回放|合成|预览|调试|0x[0-9a-f]+|诊断记录/)
  check()
  push({ ...state, link: 'online', output: 'ready' })
  await nextTick()
  for (const page of ['游戏输出', '按键映射', '诊断']) {
    await click(page)
    check()
    await click('返回首页')
  }
})

test('reset restores only mapping preferences, with immediate previews for edits', async () => {
  Object.assign(state.prefs, { enabled: false, fast: true, tray: false })
  const { ui, click } = await open()
  await click('按键映射')
  await click('按字母对应')
  await ui.get('input[type=range]').setValue(22)
  await ui.get('select[aria-label="GL"]').setValue('RB')
  await flushPromises()
  expect(state.prefs).toMatchObject({ byLetter: true, deadzone: 22, extra: ['RB', null, null] })
  await click('恢复默认')
  expect(state.prefs).toEqual({
    enabled: false,
    fast: true,
    tray: false,
    byLetter: false,
    deadzone: 8,
    extra: [null, null, null],
  })
})

test('keeps the output preference enabled through failure, exposes retry and reports failures', async () => {
  Object.assign(state, { output: 'failed', link: 'online', outputHint: '挂载失败' })
  const { ui, click } = await open()
  await click('游戏输出')
  expect(ui.text()).toContain('挂载失败')
  expect(ui.get('[role=switch]').attributes('aria-checked')).toBe('true')
  vi.mocked(bridge.act).mockRejectedValueOnce('服务错误')
  await click('重试')
  expect(ui.get('[role=alert]').text()).toContain('服务错误')
  await click('已开启')
  expect(state.prefs.enabled).toBe(false)
})

test('read-only configuration prevents saving but allows diagnosis and notice acknowledgement', async () => {
  Object.assign(state, { readOnly: true, notice: '托盘提示' })
  const { ui, click } = await open()
  expect(ui.text()).toContain('托盘提示')
  await click('知道了')
  expect(bridge.act).toHaveBeenCalledWith('dismiss', undefined)
  await click('按键映射')
  expect(ui.get('input[type=range]').attributes('disabled')).toBeDefined()
  await click('返回首页')
  await click('诊断')
  expect(ui.text()).not.toContain('诊断记录')
  await click('导出')
  expect(bridge.act).toHaveBeenCalledWith('export', undefined)
})

test('a snapshot of old preferences cannot cancel a rapid off-on sequence during a write', async () => {
  const { ui, click } = await open()
  let release!: () => void
  vi.mocked(bridge.save).mockImplementationOnce(async (prefs) => {
    await new Promise<void>((resolve) => {
      release = resolve
    })
    push((state = { ...state, prefs }))
  })
  await click('游戏输出')
  await click('已开启')
  await click('已关闭')
  push({ ...state, buttons: 1 })
  release()
  await flushPromises()
  expect(state.prefs.enabled).toBe(true)
  expect(ui.get('[role=switch]').attributes('aria-checked')).toBe('true')
})

test('edits submitted before the next preference echo preserve the previous field', async () => {
  const { ui, click } = await open()
  vi.mocked(bridge.save).mockResolvedValueOnce(undefined)
  await click('按键映射')
  await click('按字母对应')
  await ui.get('input[type=range]').setValue(17)
  await flushPromises()
  expect(state.prefs).toMatchObject({ byLetter: true, deadzone: 17 })
})

test('rejected preferences restore the last confirmed setting and give a reason', async () => {
  const { ui, click } = await open()
  vi.mocked(bridge.save).mockRejectedValueOnce('磁盘已满')
  await click('游戏输出')
  await click('已开启')
  expect(ui.get('[role=alert]').text()).toContain('磁盘已满')
  expect(ui.get('[role=switch]').attributes('aria-checked')).toBe('true')
})

test('the client requests real snapshots again after a subscription failure', async () => {
  vi.mocked(bridge.subscribe).mockRejectedValueOnce('服务不可用')
  const { ui, click } = await open()
  expect(ui.get('[role=alert]').text()).toContain('服务不可用')
  expect(ui.text()).not.toContain('搜索手柄')
  await click('重新连接')
  expect(ui.text()).toContain('搜索手柄')
})

test('connected previews preserve separate back buttons, triggers and unmapped system keys', async () => {
  state.link = 'online'
  state.output = 'disabled'
  state.prefs.enabled = false
  state.prefs.extra = ['LS', 'RB', 'A']
  state.buttons = 0x1f2020
  const { ui } = await open()
  for (const expected of [
    '实体 GL → Xbox LS',
    '实体 GR → Xbox RB',
    '实体 C → Xbox A',
    '实体 ZR → Xbox RT',
    '实体 ZL → Xbox LT',
    '实体 HOME → 未映射',
    '实体 截图 → 未映射',
  ]) {
    expect(ui.text()).toContain(expected)
  }
})

test('a busy input report cannot keep an old latency visible after interruption', async () => {
  Object.assign(state, { link: 'online', output: 'ready', p95: 0.48, hz: 63, buttons: 1 })
  const { ui } = await open()
  expect(ui.text()).toContain('0.48')
  expect(ui.text()).toContain('63')
  expect(ui.text()).not.toContain('映射预览')
  push({ ...state, link: 'interrupted' })
  await nextTick()
  expect(ui.text()).not.toContain('0.48')
  expect(ui.text()).not.toContain('已就绪')
  expect(ui.text()).not.toContain('63')
})

test('home is the only hub and offers just the supported output', async () => {
  const { ui, click } = await open()
  expect(ui.find('header nav').exists()).toBe(false)
  const options = ui.get('select[aria-label="虚拟手柄"]').findAll('option')
  expect(options.map((o) => o.text())).toEqual(['Xbox 360 · XInput'])
  for (const name of ['游戏输出', '按键映射', '诊断']) {
    await click(name)
    expect(ui.get('h1').text()).toContain(name)
    await click('返回首页')
    expect(ui.find('#pad').exists()).toBe(true)
  }
  expect(ui.find('#pad [data-key="C"]').exists()).toBe(true)
  expect(ui.findAll('[data-key="C"]')).toHaveLength(1)
})

test('Escape returns to the controller without disconnecting', async () => {
  const { ui, click } = await open()
  await click('按键映射')
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
  await nextTick()
  expect(ui.find('#pad').exists()).toBe(true)
  expect(bridge.act).not.toHaveBeenCalled()
})

test('game output directs disconnected users back to pairing', async () => {
  const { ui, click } = await open()
  await click('游戏输出')
  await click('前往连接')
  expect(ui.text()).toContain('搜索手柄')
  expect(bridge.act).not.toHaveBeenCalled()
})

test('battery gauge follows live levels, charging and disconnect', async () => {
  const { ui } = await open()
  const gauge = () => ui.get('.battery')
  expect(gauge().text()).toBe('—')
  for (const [battery, percent] of [
    [0, 0],
    [1, 11],
    [5, 56],
    [8, 89],
    [9, 100],
  ]) {
    push({ ...state, link: 'online', battery })
    await nextTick()
    expect(gauge().text()).toBe(percent + '%')
    expect(gauge().get('.charge').attributes('width')).toBe(String((18 * percent) / 100))
    expect(gauge().classes('low')).toBe(percent <= 20)
  }
  push({ ...state, link: 'online', battery: 1, charging: true })
  await nextTick()
  expect(gauge().attributes('aria-label')).toContain('充电中')
  expect(gauge().classes('low')).toBe(false)
  for (const link of ['idle', 'interrupted'] as const) {
    push({ ...state, link, battery: 9, charging: true })
    await nextTick()
    expect(gauge().text()).toBe('—')
    expect(gauge().find('.charge').exists()).toBe(false)
    expect(gauge().attributes('aria-label')).not.toContain('充电中')
  }
})

test('all three home entries use a shared circular vector icon', async () => {
  const { ui } = await open()
  const entries = ui.findAll('.entry')
  expect(entries).toHaveLength(3)
  for (const entry of entries) {
    expect(entry.text()).not.toContain('›')
    expect(entry.get('svg.entry-arrow').attributes('aria-hidden')).toBe('true')
  }
})

test('each grip triggers its own HD vibration with Bluetooth alone', async () => {
  const { ui } = await open()
  const grips = ui.findAll('button.grip')
  expect(grips).toHaveLength(2)
  expect(grips.every((g) => g.attributes('disabled') !== undefined)).toBe(true)
  push({ ...state, link: 'online', output: 'disabled', haptics: true, grip: null })
  await nextTick()
  for (const i of [0, 1]) {
    await grips[i].trigger('click')
    expect(bridge.act).toHaveBeenLastCalledWith('grip', i)
  }
  push({ ...state, link: 'online', haptics: true, grip: 1 })
  await nextTick()
  expect(grips[1].classes('pulsing')).toBe(true)
  expect(grips[0].classes('pulsing')).toBe(false)
  push({ ...state, link: 'interrupted' })
  await nextTick()
  expect(grips.every((g) => g.attributes('disabled') !== undefined)).toBe(true)
})

test('component setup is explicit, serialized and reports cancellation across navigation', async () => {
  const { click, ui } = await open()
  await click('游戏输出')
  expect(bridge.installComponent).not.toHaveBeenCalled()
  let cancel!: (reason: string) => void
  vi.mocked(bridge.installComponent).mockReturnValueOnce(new Promise((_, reject) => { cancel = reject }))
  await click('安装 VIIPER')
  await click('确认安装')
  await click('返回')
  await click('游戏输出')
  expect(ui.get('[data-install="usbip"]').attributes('disabled')).toBeDefined()
  expect(bridge.installComponent).toHaveBeenCalledExactlyOnceWith('viiper')
  cancel('已取消安装')
  await flushPromises()
  expect(ui.text()).toContain('已取消安装')
  expect(ui.get('[data-install="usbip"]').attributes('disabled')).toBeUndefined()
})

test('driver setup explains restart, allows backing out and checks the installed file again', async () => {
  const { click, ui } = await open()
  await click('游戏输出')
  await click('安装 usbip-win2')
  expect(ui.text()).toContain('重启')
  await click('取消')
  expect(bridge.installComponent).not.toHaveBeenCalled()
  await click('安装 usbip-win2')
  vi.mocked(bridge.components).mockResolvedValue({ viiper: false, usbip: true })
  vi.mocked(bridge.installComponent).mockResolvedValue('请重启 Windows')
  await click('确认安装')
  expect(bridge.installComponent).toHaveBeenCalledExactlyOnceWith('usbip')
  expect(ui.text()).toContain('请重启 Windows')
  expect(ui.get('[data-install="usbip"]').text()).toContain('已安装')
})

test('Escape dismisses setup before leaving game output and active output blocks setup', async () => {
  const { click, ui } = await open()
  await click('游戏输出')
  await click('安装 VIIPER')
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
  await nextTick()
  expect(ui.get('h1').text()).toBe('游戏输出')
  expect(ui.text()).not.toContain('确认安装')
  push({ ...state, link: 'online', output: 'ready' })
  await nextTick()
  expect(ui.get('[data-install="viiper"]').attributes('disabled')).toBeDefined()
  expect(bridge.installComponent).not.toHaveBeenCalled()
})
