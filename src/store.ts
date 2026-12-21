import { computed, ref, shallowRef } from 'vue'
import { defineStore } from 'pinia'
import { components, installComponent, type ComponentId, act, save, subscribe, type Action, type Snapshot, type Preferences } from './bridge'

export const useController = defineStore('controller', () => {
  const snapshot = shallowRef<Snapshot>()
  const draft = shallowRef<Preferences>()
  const prefs = computed(() => draft.value ?? snapshot.value?.prefs)
  const error = ref('')
  const rates = ref<number[]>([])
  let sampledAt = -Infinity
  let saving = false

  function receive(next: Snapshot) {
    snapshot.value =
      next.link !== 'online' && next.output === 'ready'
        ? { ...next, output: 'waiting', p95: null, outputHint: '等待有效蓝牙输入。' }
        : next
    const now = performance.now()
    if (next.link !== 'online' || next.hz == null || now - sampledAt > 2000) {
      if (rates.value.length) rates.value = []
      sampledAt = -Infinity
    }
    if (next.link === 'online' && next.hz != null && now - sampledAt >= 1000) {
      sampledAt = now
      rates.value = [...rates.value.slice(-29), next.hz]
    }
    // A pre-save snapshot can match the last edit after two rapid toggles.
    // Only clear a draft after its write completes, or on a read-only transition.
    if (saving && !next.readOnly) return
    const p = draft.value
    const current = next.prefs
    if (
      p &&
      (next.readOnly ||
        (p.enabled === current.enabled &&
          p.byLetter === current.byLetter &&
          p.tray === current.tray &&
          p.fast === current.fast &&
          p.deadzone === current.deadzone &&
          p.extra.every((key, i) => key === current.extra[i])))
    )
      draft.value = undefined
  }

  async function connect() {
    error.value = ''
    try {
      await subscribe(receive)
    } catch (reason) {
      error.value = '无法连接桌面服务。' + String(reason)
    }
  }

  async function send(action: Action, index?: number) {
    error.value = ''
    try {
      await act(action, index)
    } catch (reason) {
      error.value = String(reason)
    }
  }

  // Serialize writes and merge edits until Rust echoes the effective preferences.
  async function edit(patch: Partial<Preferences>) {
    if (snapshot.value?.readOnly || !prefs.value) return
    draft.value = { ...prefs.value, ...patch }
    if (saving) return
    saving = true
    error.value = ''
    try {
      while (draft.value) {
        const next: Preferences = draft.value
        await save(next)
        if (next === draft.value) break
      }
    } catch (reason) {
      draft.value = undefined
      error.value = '无法保存设置。' + String(reason)
    } finally {
      saving = false
    }
  }

  const detected = ref<Record<ComponentId, boolean>>()
  const installing = ref<ComponentId>()
  const checking = ref(false)
  const setupMessage = ref('')

  async function inspectComponents() {
    if (checking.value || installing.value) return
    checking.value = true
    setupMessage.value = ''
    try {
      detected.value = await components()
    } catch (reason) {
      detected.value = undefined
      setupMessage.value = String(reason)
    } finally {
      checking.value = false
    }
  }

  async function setup(id: ComponentId) {
    if (checking.value || installing.value) return
    installing.value = id
    let message: string
    try {
      message = await installComponent(id)
    } catch (reason) {
      message = String(reason)
    } finally {
      installing.value = undefined
    }
    await inspectComponents()
    setupMessage.value = message + setupMessage.value
  }

  return {
    snapshot, prefs, rates, error, connect, send, edit,
    detected, installing, checking, setupMessage, inspectComponents, setup,
  }
})
