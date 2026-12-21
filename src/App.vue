<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue'
import { storeToRefs } from 'pinia'
import { useController } from './store'
import { eventText, linkLabels, mapped, outputLabels, radioLabels } from './display'
import ControllerPad from './ControllerPad.vue'
import OutputSetup from './OutputSetup.vue'
import Mapping from './Mapping.vue'
import EntryArrow from './EntryArrow.vue'

const store = useController()
const { snapshot: s, prefs: p, error, rates } = storeToRefs(store)
const { edit, send } = store
onMounted(store.connect)

const outputs = [{ kind: 'xbox360', label: 'Xbox 360 · XInput' }] as const
type Page = 'home' | 'game' | 'mapping' | 'diag'
const outputSetup = ref<InstanceType<typeof OutputSetup>>()
function escapeHome(event: KeyboardEvent) {
  if (
    event.key === 'Escape' &&
    page.value !== 'home' &&
    !event.isComposing &&
    !(event.target instanceof HTMLSelectElement)
  )
    if (!outputSetup.value?.cancel()) void navigate('home')
}
onMounted(() => window.addEventListener('keydown', escapeHome))
onUnmounted(() => window.removeEventListener('keydown', escapeHome))
const page = ref<Page>('home')
async function navigate(key: Page) {
  page.value = key
  await nextTick()
  document.querySelector('h1')?.focus({ preventScroll: true })
  document.documentElement.scrollTop = 0
}
const idle = computed(() => s.value?.link === 'idle' || s.value?.link === 'error')
const online = computed(() => s.value?.link === 'online')
const battery = computed(() => {
  const level = s.value?.battery
  return online.value && level != null ? Math.round((level * 100) / 9) : null
})
const charging = computed(() => online.value && s.value?.charging)
const batteryLabel = computed(() => {
  const value = battery.value == null ? '电量未知' : '估计电量 ' + battery.value + '%'
  return charging.value ? value + '，充电中' : value
})
const retry = computed(() => ['missing', 'failed'].includes(s.value?.output ?? ''))
const radioOff = computed(() => s.value?.radio === 'off' || s.value?.radio === 'error')
const outputClass = computed(() => ({ good: s.value?.output === 'ready', warn: retry.value }))
const hint = computed(() => {
  if (online.value) return retry.value ? '蓝牙输入正常，可在游戏输出中排查异常。' : s.value?.outputHint
  if (radioOff.value) return '请在 Windows 设置中打开蓝牙，然后重新检查。'
  return s.value?.hint || '拔掉 USB 线，点击搜索，再长按顶部的 SYNC 键，直到指示灯循环闪烁。'
})
const trend = computed(() => {
  const peak = Math.max(1, ...rates.value)
  return rates.value.map((hz, i, a) => (30 - a.length + i) * 10 + ',' + (51 - (42 * hz) / peak)).join(' ')
})
</script>

<template>
  <div class="wrap">
    <header>
      <div class="logo">
        <svg viewBox="0 0 34 34" aria-hidden="true">
          <rect width="34" height="34" rx="10" fill="#75edce" />
          <path
            d="M9 25V9h9a5 5 0 0 1 0 10H9m13 3v5m-2.5-2.5h5"
            fill="none"
            stroke="#112b2a"
            stroke-width="2.6"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        Paviko
      </div>
      <button v-if="page !== 'home'" class="back" @click="navigate('home')">← 返回首页 <kbd>Esc</kbd></button>
      <span v-else-if="s" class="radio" :class="{ warn: radioOff }">
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2">
          <path d="m5 6 13 11-6 5V2l6 5L5 18" />
        </svg>
        蓝牙{{ radioLabels[s.radio] }}
      </span>
    </header>
    <div v-if="error" role="alert" class="banner row warn">
      {{ error }}
      <button v-if="s" @click="error = ''">关闭</button>
      <button v-else @click="store.connect">重新连接</button>
    </div>
    <main v-if="s && p">
      <div v-if="s.notice" role="status" class="banner row">
        {{ s.notice }} <button @click="send('dismiss')">知道了</button>
      </div>
      <p v-if="s.readOnly" class="warn mt-3">当前配置只读。已暂停设置更改。</p>

      <template v-if="page === 'home'">
        <div class="intro row home-intro">
          <div>
            <h1 tabindex="-1">Switch 2 Pro Controller</h1>
            <p role="status">{{ hint }}</p>
          </div>
          <button v-if="idle && radioOff" class="primary" @click="navigate('diag')">查看诊断</button>
          <button v-else-if="idle" class="primary search" @click="send('scan')">
            <svg
              viewBox="0 0 24 24"
              width="18"
              height="18"
              stroke="currentColor"
              stroke-width="2.2"
              fill="none"
            >
              <circle cx="10" cy="10" r="7" />
              <path d="m15 15 6 6" /></svg
            >搜索手柄
          </button>
          <button v-else @click="send('disconnect')">
            {{ ['scanning', 'choosing'].includes(s.link) ? '取消搜索' : '断开连接' }}
          </button>
        </div>
        <section v-if="s.link === 'choosing'" class="panel flex flex-wrap items-center gap-3 mb-4">
          <h2>选择手柄</h2>
          <button v-for="(c, i) in s.candidates" :key="i" @click="send('choose', i)">
            尾号 {{ c.suffix }} · {{ c.rssi }} dBm
          </button>
        </section>
        <div class="dashboard">
          <section class="panel hero">
            <div class="row">
              <span class="status" :class="{ good: online, warn: radioOff || s.link === 'error' }">{{
                idle && radioOff ? '蓝牙不可用' : linkLabels[s.link]
              }}</span>
              <span
                class="battery"
                role="img"
                :title="batteryLabel"
                :aria-label="batteryLabel"
                :class="{
                  low: !charging && battery != null && battery <= 20,
                  charging,
                  unknown: battery == null,
                }"
              >
                <svg v-if="charging" width="12" height="16" viewBox="0 0 12 16" aria-hidden="true">
                  <path fill="currentColor" d="M7 0 1 9h4l-1 7 7-10H7Z" />
                </svg>
                <svg width="28" height="16" viewBox="0 0 28 16" aria-hidden="true">
                  <rect
                    x="1"
                    y="1"
                    width="23"
                    height="14"
                    rx="3"
                    stroke="currentColor"
                    stroke-width="1.5"
                    fill="none"
                  />
                  <rect x="26" y="5" width="2" height="6" rx="1" fill="currentColor" />
                  <rect
                    v-if="battery != null"
                    class="charge"
                    x="3.5"
                    y="3.5"
                    :width="(18 * battery) / 100"
                    height="9"
                    rx="1"
                    fill="currentColor"
                  />
                </svg>
                {{ battery == null ? '—' : battery + '%' }}
              </span>
            </div>
            <div class="pad-stage">
              <ControllerPad
                v-memo="[s.buttons, ...s.sticks, online]"
                :buttons="s.buttons"
                :sticks="s.sticks"
                :active="online"
              />
              <div class="grip-controls" role="group" aria-label="HD 震动">
                <button
                  v-for="(name, side) in ['左', '右']"
                  :key="name"
                  class="grip"
                  :class="{ pulsing: online && s.grip === side }"
                  :disabled="!online || !s.haptics"
                  :aria-label="name + '握把 HD 震动'"
                  :title="
                    !online
                      ? '请先连接手柄'
                      : !s.haptics
                        ? '震动通道未就绪，请查看连接诊断'
                        : name + '握把 HD 震动'
                  "
                  @click="send('grip', side)"
                >
                  <svg
                    width="22"
                    height="22"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2"
                    stroke-linecap="round"
                    aria-hidden="true"
                  >
                    <path d="M3 10v4m4-8v12m5-15v18m5-14v10m4-7v4" />
                  </svg>
                </button>
                <span aria-hidden="true">{{
                  online && s.grip != null ? (s.grip === 0 ? '左' : '右') + '握把震动中' : 'HD 震动'
                }}</span>
              </div>
            </div>
            <div class="row bottom">
              <span class="event" aria-live="polite">{{ eventText(s) }}</span>
              <button class="entry" @click="navigate('mapping')">按键映射 <EntryArrow /></button>
            </div>
          </section>
          <div class="side">
            <section class="panel">
              <div class="row">
                <h2>
                  <button class="entry" @click="navigate('game')">游戏输出 <EntryArrow /></button>
                </h2>
                <span class="status" :class="outputClass">{{ outputLabels[s.output] }}</span>
              </div>
              <label class="line"
                ><span>虚拟手柄</span>
                <select aria-label="虚拟手柄" :disabled="s.readOnly" value="xbox360">
                  <option v-for="item in outputs" :key="item.kind" :value="item.kind">
                    {{ item.label }}
                  </option>
                </select>
              </label>
              <label class="line"
                ><span>ABXY 布局</span>
                <select
                  :value="String(p.byLetter)"
                  :disabled="s.readOnly"
                  @change="edit({ byLetter: ($event.target as HTMLSelectElement).value === 'true' })"
                >
                  <option value="false">按位置对应</option>
                  <option value="true">按字母对应</option>
                </select>
              </label>
              <div v-if="retry" class="row retry">
                <small class="warn">{{ s.outputHint }}</small
                ><button class="link" @click="send('retry')">重试输出</button>
              </div>
            </section>
            <section class="panel">
              <div class="row">
                <h2>
                  <button class="entry" @click="navigate('diag')">连接诊断 <EntryArrow /></button>
                </h2>
                <small>近 30 秒</small>
              </div>
              <div class="stats">
                <div>
                  <small>蓝牙回报率</small>
                  <div class="metric">{{ online ? (s.hz ?? '—') : '—' }} <small>Hz</small></div>
                </div>
                <div>
                  <small>转发延迟</small>
                  <div class="metric">
                    {{ s.output === 'ready' ? (s.p95?.toFixed(2) ?? '—') : '—' }} <small>ms</small>
                  </div>
                </div>
              </div>
              <svg
                class="w-full h-12 chart"
                viewBox="0 0 300 55"
                preserveAspectRatio="none"
                role="img"
                aria-label="蓝牙回报率趋势"
              >
                <path d="M0 12H300M0 32H300M0 52H300" stroke="var(--line)" stroke-dasharray="3 4" />
                <defs>
                  <linearGradient id="area" x2="0" y2="1">
                    <stop stop-color="var(--accent)" stop-opacity=".24" />
                    <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
                  </linearGradient>
                </defs>
                <polygon
                  v-if="rates.length > 1"
                  :points="[(30 - rates.length) * 10 + ',54', trend, '290,54'].join(' ')"
                  fill="url(#area)"
                />
                <polyline :points="trend" stroke="var(--accent)" stroke-width="2" fill="none" />
              </svg>
              <small>{{ online ? '延迟为本机转发耗时的第 95 百分位。' : '连接手柄后显示实时数据' }}</small>
            </section>
          </div>
        </div>
      </template>

      <template v-else-if="page === 'game'">
        <div class="intro row">
          <div>
            <h1 tabindex="-1">游戏输出</h1>
            <p>开启后，支持 XInput 的游戏可识别你的手柄。</p>
          </div>
          <button
            class="switch"
            role="switch"
            aria-label="启用 Xbox 360 游戏输出"
            :aria-checked="p.enabled"
            :disabled="s.readOnly"
            @click="edit({ enabled: !p.enabled })"
          >
            {{ p.enabled ? '已开启' : '已关闭' }}
          </button>
        </div>
        <OutputSetup ref="outputSetup" :active="s.output === 'ready' || s.output === 'starting'" :repair="retry" />
        <div class="duo">
          <section class="panel">
            <div class="row">
              <h2>输入与输出</h2>
              <button class="link" @click="navigate('diag')">连接诊断 →</button>
            </div>
            <div class="flow">
              <div class="endpoint">
                <small>蓝牙输入</small><b>Switch 2 Pro</b
                ><span class="status" :class="{ good: online }">{{ linkLabels[s.link] }}</span>
              </div>
              <div class="arrow" aria-hidden="true">{{ s.output === 'ready' ? '→' : '···' }}</div>
              <div class="endpoint">
                <small>XInput</small><b>Xbox 360</b
                ><span class="status" :class="outputClass">{{ outputLabels[s.output] }}</span>
              </div>
            </div>
            <div class="explain" role="status">{{ s.outputHint }}</div>
            <button v-if="retry" class="primary" @click="send('retry')">重试 Xbox 输出</button>
            <button v-else-if="idle" class="primary" @click="navigate('home')">前往连接</button>
            <p v-else-if="s.output === 'ready'">如需震动，请在游戏中开启手柄震动。</p>
          </section>
          <section class="panel">
            <div class="row">
              <h2>Xbox 按键</h2>
              <button class="link" @click="navigate('mapping')">编辑映射 →</button>
            </div>
            <div class="line"><span>ABXY 布局</span>{{ p.byLetter ? '按字母对应' : '按位置对应' }}</div>
            <div class="line">
              <span>实体 B</span><strong class="good">Xbox {{ mapped('B', p) }}</strong>
            </div>
            <div class="line"><span>扳机 ZL / ZR</span>LT / RT · 数字</div>
            <div class="line"><span>GL / GR / C</span>{{ p.extra.filter(Boolean).length }} / 3 已映射</div>
            <p>改变布局只影响键值。游戏看到的设备始终是 Xbox 360，按键图标由游戏决定。</p>
          </section>
        </div>
      </template>

      <Mapping v-else-if="page === 'mapping'" :prefs="p" :locked="s.readOnly" />

      <template v-else>
        <div class="intro row">
          <div>
            <h1 tabindex="-1">连接诊断</h1>
            <p>检查输入、输出组件与虚拟设备。</p>
          </div>
          <button @click="send('check')">重新检查</button>
        </div>
        <section class="panel check">
          <div class="row">
            <div>
              <h2>01　Windows 蓝牙</h2>
              <p>{{ radioOff ? '请在系统设置中检查蓝牙适配器。' : '使用 Windows 低功耗蓝牙（BLE）。' }}</p>
            </div>
            <span class="status" :class="{ good: s.radio === 'available', warn: radioOff }">{{
              radioLabels[s.radio]
            }}</span>
          </div>
          <div class="row">
            <div>
              <h2>02　手柄输入</h2>
              <p>{{ s.hint }}</p>
              <p>{{ s.metrics }}</p>
            </div>
            <span class="status" :class="{ good: online }">{{ linkLabels[s.link] }}</span>
          </div>
          <div class="row">
            <div>
              <h2>03　Xbox 输出组件</h2>
              <p>VIIPER · usbip-win2</p>
              <p>{{ s.outputHint }}</p>
            </div>
            <button v-if="retry" @click="send('retry')">重试输出</button>
          </div>
          <div class="row">
            <div>
              <h2>04　虚拟 Xbox 360</h2>
              <p>使用 XInput 连接游戏</p>
            </div>
            <span class="status" :class="outputClass">{{ outputLabels[s.output] }}</span>
          </div>
          <div class="flex flex-wrap gap-5 mt-5 items-center">
            <button class="link" @click="send('settings')">Windows 蓝牙设置 →</button>
            <label
              ><input
                type="checkbox"
                :checked="p.fast"
                :disabled="s.readOnly"
                @change="edit({ fast: !p.fast })"
              />
              蓝牙高吞吐模式</label
            >
            <label
              ><input
                type="checkbox"
                :checked="p.tray"
                :disabled="s.readOnly"
                @change="edit({ tray: !p.tray })"
              />
              关闭窗口时最小化到托盘</label
            >
          </div>
        </section>
        <section class="panel mt-4">
          <div class="row">
            <div>
              <h2>诊断日志</h2>
              <p>仅包含本次使用期间的连接和输出状态。</p>
            </div>
            <button @click="send('export')">导出日志</button>
          </div>
        </section>
      </template>
    </main>
    <p v-else-if="!error" role="status" class="mt-6">正在连接桌面服务…</p>
  </div>
</template>
