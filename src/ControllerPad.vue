<script setup lang="ts">
import { computed } from 'vue'
import { keys, face } from './display'
import type { Snapshot } from './bridge'

const props = defineProps<{ buttons: number; sticks: Snapshot['sticks']; active: boolean }>()
const pressed = computed(() => new Set(keys.filter((_, i) => props.active && props.buttons & (1 << i))))
const shoulders = ['ZL', 'L', 'R', 'ZR'] as const
const dpad = ['↑', '→', '↓', '←'] as const
const sticks = ['LS', 'RS'] as const
function offset(i: number) {
  const axis = (index: number) => (props.active ? Math.round((props.sticks[index] / 32768) * 24) : 0)
  return 'translate(' + axis(i * 2) + ' ' + -axis(i * 2 + 1) + ')'
}
</script>

<template>
  <svg
    id="pad"
    viewBox="0 65 974 795"
    role="img"
    aria-label="Switch 2 Pro 正面，顶部肩键，底部中央为 C 键，GL 和 GR 为背键"
  >
    <defs>
      <linearGradient id="shell" x2=".08" y2="1">
        <stop stop-color="#84898e" />
        <stop offset=".05" stop-color="#50545a" />
        <stop offset=".36" stop-color="#33363b" />
        <stop offset=".8" stop-color="#1c1e21" />
        <stop offset="1" stop-color="#303337" />
      </linearGradient>
      <linearGradient id="plate" x2="0" y2="1">
        <stop stop-color="#777b80" />
        <stop offset=".08" stop-color="#53575d" />
        <stop offset=".49" stop-color="#34373c" />
        <stop offset="1" stop-color="#202226" />
      </linearGradient>
      <linearGradient id="cap" x2="0" y2="1">
        <stop stop-color="#85888d" />
        <stop offset=".12" stop-color="#50545a" />
        <stop offset="1" stop-color="#25272b" />
      </linearGradient>
      <radialGradient id="thumb">
        <stop stop-color="#323539" />
        <stop offset=".65" stop-color="#44474c" />
        <stop offset=".74" stop-color="#17181b" />
        <stop offset=".8" stop-color="#61646a" />
        <stop offset=".96" stop-color="#383b40" />
        <stop offset="1" stop-color="#16171b" />
      </radialGradient>
      <radialGradient id="well">
        <stop offset=".64" stop-color="#101113" />
        <stop offset=".83" stop-color="#202227" />
        <stop offset="1" stop-color="#4c5056" />
      </radialGradient>
      <filter id="shadow" x="-20%" y="-20%" width="140%" height="160%">
        <feDropShadow dx="0" dy="18" stdDeviation="15" flood-color="#071221" flood-opacity=".24" />
      </filter>
    </defs>
    <g fill="#c6c9ce" stroke="#7e848c" stroke-width="2">
      <path d="M144 263Q178 175 315 175L375 202H599L659 175Q796 175 830 263Z" />
      <rect x="353" y="178" width="26" height="10" rx="5" />
      <rect x="452" y="184" width="70" height="13" rx="6" fill="#22252a" />
    </g>
    <path
      d="M145 252Q94 260 50 657C26 825 162 838 204 748L260 638Q270 618 296 618H678Q704 618 714 638L770 748C812 838 948 825 924 657Q880 260 829 252Q735 192 610 196H364Q239 192 145 252Z"
      fill="url(#shell)"
      stroke="#1a1b1e"
      stroke-width="3"
      filter="url(#shadow)"
    />
    <path
      d="M145 252Q207 190 487 196Q767 190 829 252Q894 404 751 565Q728 596 672 596H302Q246 596 223 565Q80 404 145 252Z"
      fill="url(#plate)"
      stroke="#17191c"
      stroke-width="2"
    />
    <path
      d="M150 252Q225 191 487 198Q749 191 824 252"
      fill="none"
      stroke="#aeb4bc"
      opacity=".38"
      stroke-width="5"
    />
    <g
      v-for="(key, i) in shoulders"
      :key="key"
      :data-key="key"
      :class="{ lit: pressed.has(key) }"
      :transform="'translate(' + [166, 257, 717, 808][i] + ' 123)'"
    >
      <rect
        x="-39"
        y="-24"
        width="78"
        height="48"
        rx="14"
        fill="url(#cap)"
        stroke="#181a1f"
        stroke-width="3"
      />
      <text y="10" font-size="30">{{ key }}</text>
    </g>
    <g v-if="!active" fill="none" stroke="var(--accent)" stroke-width="4">
      <circle cx="366" cy="183" r="17" />
      <path d="M366 166V122H424" />
      <text x="487" y="132" stroke="none" style="fill: var(--accent)" font-size="30">SYNC</text>
    </g>
    <g
      v-for="(key, i) in ['−', '+']"
      :key="key"
      :data-key="key"
      :class="{ lit: pressed.has(key) }"
      :transform="'translate(' + (i ? 593 : 381) + ' 296)'"
    >
      <circle r="22" fill="url(#cap)" stroke="#121418" stroke-width="4" />
      <text font-size="35" y="11">{{ key }}</text>
    </g>
    <rect
      data-key="截图"
      :class="{ lit: pressed.has('截图') }"
      x="415"
      y="346"
      width="38"
      height="38"
      rx="6"
      fill="url(#cap)"
      stroke="#101215"
      stroke-width="3"
    />
    <circle cx="434" cy="365" r="12" fill="none" stroke="#121418" stroke-width="3" />
    <circle
      data-key="HOME"
      :class="{ lit: pressed.has('HOME') }"
      cx="541"
      cy="365"
      r="23"
      fill="url(#cap)"
      stroke="#111316"
      stroke-width="3"
    />
    <path d="M526 364l15-13 15 13h-4v11h-22v-11Z" fill="#111316" />
    <g data-key="C" :class="{ lit: pressed.has('C') }" transform="translate(487 555)">
      <rect
        x="-20"
        y="-20"
        width="40"
        height="40"
        rx="6"
        fill="url(#cap)"
        stroke="#101215"
        stroke-width="3"
      />
      <text y="10" font-size="29">C</text>
    </g>
    <g v-for="(key, i) in sticks" :key="key" :transform="i ? 'translate(593 489)' : 'translate(250 365)'">
      <circle r="81" fill="url(#well)" />
      <g :data-stick="key" :transform="offset(i)">
        <circle
          :data-key="key"
          :class="{ lit: pressed.has(key) }"
          r="57"
          fill="url(#thumb)"
          stroke="#121417"
          stroke-width="3"
        />
        <circle r="48" fill="none" stroke="#aaaeb3" stroke-width="3" stroke-dasharray="1 3" />
      </g>
    </g>
    <g transform="translate(359 489)">
      <path
        d="M-24-69H24V-24H69V24H24V69H-24V24H-69V-24H-24Z"
        stroke="#101114"
        stroke-linejoin="round"
        stroke-width="8"
        fill="#34373c"
      />
      <g
        v-for="(key, i) in dpad"
        :key="key"
        :data-key="key"
        :class="{ lit: pressed.has(key) }"
        :transform="'rotate(' + i * 90 + ')'"
      >
        <rect x="-20" y="-65" width="40" height="48" rx="4" fill="url(#cap)" />
        <path d="M-8-40L0-52L8-40Z" :fill="pressed.has(key) ? '#10282b' : '#c6ccd1'" />
      </g>
    </g>
    <g
      v-for="(key, i) in face"
      :key="key"
      :data-key="key"
      :class="{ lit: pressed.has(key) }"
      :transform="'translate(' + [786, 715, 715, 644][i] + ' ' + [365, 426, 303, 365][i] + ')'"
    >
      <circle r="36" fill="url(#cap)" stroke="#101215" stroke-width="4" />
      <text y="12" font-size="33">{{ key }}</text>
    </g>
    <g
      v-for="(key, i) in ['GL', 'GR']"
      :key="key"
      :data-key="key"
      :class="{ lit: pressed.has(key) }"
      :transform="'translate(' + (i ? 618 : 356) + ' 719)'"
    >
      <rect
        x="-48"
        y="-26"
        width="96"
        height="52"
        rx="17"
        fill="url(#cap)"
        stroke="#16181c"
        stroke-width="3"
      />
      <text y="10" font-size="30">{{ key }}</text>
    </g>
    <text x="487" y="729" style="fill: var(--muted)" font-size="28">背键</text>
  </svg>
</template>
