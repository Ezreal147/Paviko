<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { type ComponentId } from './bridge'
import { useController } from './store'

const props = defineProps<{ active: boolean; repair: boolean }>()
const items = [
  { id: 'viiper', name: 'VIIPER', version: '0.10.1' },
  { id: 'usbip', name: 'usbip-win2', version: '0.9.8.1' },
] as const
const store = useController()
const selected = ref<ComponentId>()
const current = computed(() => items.find(item => item.id === selected.value))
const busy = computed(() => store.installing || store.checking)
const cancelButton = ref<HTMLButtonElement>()
function cancel() {
  if (!selected.value) return false
  const id = selected.value
  selected.value = undefined
  document.querySelector<HTMLButtonElement>('[data-install="' + id + '"]')?.focus()
  return true
}
defineExpose({ cancel })
watch(() => props.active, active => { if (active) cancel() })
function select(id: ComponentId) {
  selected.value = id
  store.setupMessage = ''
  void nextTick(() => cancelButton.value?.focus())
}
async function install() {
  if (!selected.value || busy.value || props.active) return
  const id = selected.value
  selected.value = undefined
  await store.setup(id)
}
onMounted(() => { if (!busy.value) void store.inspectComponents() })
</script>

<template>
  <section class="panel setup" aria-label="输出组件">
    <div class="row">
      <h2>输出组件</h2>
      <button class="link" :disabled="!!busy || !!selected" @click="store.inspectComponents()">
        {{ store.checking ? '正在检查…' : '重新检查' }}
      </button>
    </div>
    <div class="packages">
      <div class="row package" v-for="item in items" :key="item.id">
        <div><strong>{{ item.name }}</strong> <small>{{ item.version }}</small></div>
        <button
          :data-install="item.id"
          :class="{ good: store.detected?.[item.id] }"
          :disabled="!!busy || active || !store.detected || (store.detected[item.id] && !(repair && item.id === 'usbip'))"
          @click="select(item.id)"
        >
          <template v-if="store.installing === item.id">安装中…</template>
          <template v-else-if="!store.detected">待检查</template>
          <template v-else-if="store.detected[item.id]">{{ repair && item.id === 'usbip' ? '重新安装驱动' : '已安装' }}</template>
          <template v-else>安装 {{ item.name }}</template>
        </button>
      </div>
    </div>
    <div v-if="current && !active" class="consent">
      <p>从 GitHub 官方发布页下载 {{ current.name }} {{ current.version }}，校验文件和签名。请在 Windows 提示时允许 PowerShell 使用管理员权限。</p>
      <p v-if="selected === 'usbip'">将打开驱动安装向导，请使用默认目录。完成后可能需要重启 Windows。</p>
      <p v-else>将安装到 C:\Program Files\VIIPER，不会启动常驻服务。</p>
      <div class="group">
        <button ref="cancelButton" @click="cancel">取消</button>
        <button class="primary" :disabled="!!busy" @click="install">确认安装</button>
      </div>
    </div>
    <p v-else-if="store.installing" role="status">正在处理安装，请留意 Windows 授权提示或安装向导。</p>
    <p v-else-if="store.setupMessage" role="status">{{ store.setupMessage }}</p>
    <p v-else-if="active && store.detected && (!store.detected.viiper || !store.detected.usbip)">请先关闭游戏输出再安装组件。</p>
  </section>
</template>

<style scoped>
.setup { margin-bottom: 18px; padding: 16px 24px; }
.packages { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-top: 10px; }
.package { background: var(--inset); border-radius: 12px; padding: 10px 14px; }
.package button { padding: 6px 12px; white-space: nowrap; }
.package small { margin-left: 4px; }
.package button.good:disabled { opacity: 1; border: none; background: transparent; }
.setup p, .consent .group { margin-top: 10px; }
@media (max-width: 820px) {
  .packages { grid-template-columns: 1fr; gap: 6px; }
}
</style>
