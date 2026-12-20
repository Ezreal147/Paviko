<script setup lang="ts">
import { ref } from 'vue'
import type { Preferences, Target } from './bridge'
import { face, mapped, extras, targets } from './display'
import { useController } from './store'

const props = defineProps<{ prefs: Preferences; locked: boolean }>()

const { edit } = useController()
const preview = ref<number>()
function commitDeadzone(event: Event) {
  edit({ deadzone: (event.target as HTMLInputElement).valueAsNumber })
  preview.value = undefined
}

function bind(i: number, event: Event) {
  const extra: Preferences['extra'] = [...props.prefs.extra]
  extra[i] = ((event.target as HTMLSelectElement).value as Target) || null
  edit({ extra })
}
</script>

<template>
  <div class="intro row">
    <div>
      <h1 tabindex="-1">按键映射</h1>
      <p>更改会自动保存。恢复默认仅重置布局、扩展按键和死区。</p>
    </div>
    <button :disabled="locked" @click="edit({ byLetter: false, deadzone: 8, extra: [null, null, null] })">
      恢复默认
    </button>
  </div>
  <div class="duo">
    <section class="panel">
      <h2>动作键布局</h2>
      <p>左侧为手柄按键，右侧为对应的 Xbox 按键。</p>
      <div class="pairing">
        <button
          v-for="mode in [false, true]"
          :key="String(mode)"
          :disabled="locked"
          :aria-pressed="prefs.byLetter === mode"
          @click="edit({ byLetter: mode })"
        >
          {{ mode ? '按字母对应' : '按位置对应' }}
        </button>
      </div>
      <div class="keygrid">
        <div v-for="key in face" :key="key">
          <kbd>{{ key }}</kbd> → <kbd>{{ mapped(key, prefs) }}</kbd>
        </div>
      </div>
    </section>
    <section class="panel">
      <h2>摇杆死区</h2>
      <p>调高死区可过滤轻微漂移，也会减弱小幅操作。</p>
      <label for="dz" class="row"
        >左右摇杆联动 <output class="value">{{ preview ?? prefs.deadzone }}%</output></label
      >
      <input
        id="dz"
        type="range"
        min="0"
        max="30"
        :disabled="locked"
        :value="preview ?? prefs.deadzone"
        @input="preview = ($event.target as HTMLInputElement).valueAsNumber"
        @change="commitDeadzone"
      />
      <hr />
      <h2>扩展按键</h2>
      <label v-for="(key, i) in extras" :key="key" class="line"
        >{{ key }}
        <select :aria-label="key" :disabled="locked" :value="prefs.extra[i] ?? ''" @change="bind(i, $event)">
          <option value="">不映射</option>
          <option v-for="target in targets" :key="target" :value="target">Xbox {{ target }}</option>
        </select>
      </label>
    </section>
  </div>
</template>
