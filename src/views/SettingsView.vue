<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api, playerApi } from "@/api";
import { useSettingsStore } from "@/stores/settings";
import type { DependencyStatus, InterpMode, QualityEnhancer } from "@/types";

const settingsStore = useSettingsStore();
const deps = ref<DependencyStatus | null>(null);
const checking = ref(false);
const installingSvp = ref(false);
const installingRife = ref(false);

const interpOptions: { value: InterpMode; label: string; desc: string; zeroDep?: boolean }[] = [
  { value: "off", label: "关闭补帧", desc: "原始帧率播放，资源占用最低" },
  { value: "builtin", label: "内置运动补偿", desc: "mpv GPU interpolation，零 CPU 开销", zeroDep: true },
  { value: "svp", label: "SVP 插帧", desc: "VapourSynth + SVPflow，高质量向量场" },
  { value: "rife", label: "RIFE AI 补帧", desc: "AI 神经网络，需 NVIDIA GPU" },
];

const qeOptions: { value: QualityEnhancer; label: string; desc: string; icon: string }[] = [
  { value: "off", label: "关闭", desc: "不做画质处理", icon: "🚫" },
  { value: "sharpen", label: "内置锐化", desc: "placebO 内置轻度锐化，零开销", icon: "✨" },
  { value: "realesrgan", label: "Real-ESRGAN", desc: "AI 超分（动漫优化），首次自动下载 shader", icon: "🦾" },
  { value: "fsrcnnx", label: "FSRCNNX", desc: "快速轻量超分，显存占用低", icon: "⚡" },
  { value: "anime4k", label: "Anime4K", desc: "动漫线条增强", icon: "🎨" },
];

const fpsOptions = [60, 120, 144];
const blockTypeOptions = [
  { value: "scroll", label: "滚动" },
  { value: "top", label: "顶部" },
  { value: "bottom", label: "底部" },
  { value: "color", label: "彩色" },
];

async function toggleBlockType(value: string, checked: boolean) {
  const current = settingsStore.settings.danmakuBlockTypes;
  const next = checked ? [...new Set([...current, value])] : current.filter((v) => v !== value);
  await settingsStore.update({ danmakuBlockTypes: next });
}

async function checkDeps() {
  checking.value = true;
  try {
    deps.value = await api.checkInterpDeps();
  } finally {
    checking.value = false;
  }
}

async function installSvp() {
  installingSvp.value = true;
  try {
    await api.openInterpDownload("svp");
    setTimeout(checkDeps, 3000);
  } finally {
    installingSvp.value = false;
  }
}

async function installRife() {
  installingRife.value = true;
  try {
    await api.openInterpDownload("rife");
    setTimeout(checkDeps, 3000);
  } finally {
    installingRife.value = false;
  }
}

async function pickInterp(mode: InterpMode) {
  if (mode === "svp") {
    if (!deps.value?.svpflow) {
      await checkDeps();
      return;
    }
  } else if (mode === "rife") {
    if (!deps.value?.rife) {
      await checkDeps();
      return;
    }
  }
  await settingsStore.setInterpMode(mode);
}

async function pickQe(mode: QualityEnhancer) {
  await settingsStore.update({ qualityEnhancer: mode });
  try {
    await playerApi.setQualityEnhancer(mode);
  } catch (e) {
    console.warn("画质增强设置失败（未播放时可忽略）：", e);
  }
}

function isDisabled(mode: InterpMode): boolean {
  if (!deps.value) return false;
  if (mode === "svp") return !deps.value.svpflow;
  if (mode === "rife") return !deps.value.rife;
  return false;
}

onMounted(checkDeps);
</script>

<template>
  <div class="mx-auto max-w-3xl px-6 py-6">
    <h2 class="mb-6 text-xl font-bold text-bili-text">设置</h2>

    <!-- 补帧设置 -->
    <section class="mb-8 rounded-bili bg-white p-6 shadow-card">
      <h3 class="mb-4 text-base font-semibold">补帧设置</h3>

      <!-- 零依赖（开箱即用） -->
      <div class="mb-3 text-xs font-medium text-green-700">✅ 开箱即用（无需额外安装）</div>
      <div class="mb-4 grid grid-cols-2 gap-3">
        <button
          v-for="opt in interpOptions.filter(o => o.zeroDep || o.value === 'off')"
          :key="opt.value"
          :disabled="isDisabled(opt.value)"
          :class="[
            'rounded-bili border p-4 text-left transition-colors',
            settingsStore.settings.interpMode === opt.value
              ? 'border-bili-pink bg-bili-pink-light'
              : 'border-bili-line hover:border-bili-pink',
          ]"
          @click="pickInterp(opt.value)"
        >
          <div class="font-medium">{{ opt.label }}</div>
          <div class="mt-1 text-xs text-bili-faint">{{ opt.desc }}</div>
          <div
            v-if="opt.zeroDep"
            class="mt-2 text-[11px] text-green-600"
          >🟢 零依赖，已随应用打包</div>
        </button>
      </div>

      <!-- 高级（需外部环境） -->
      <div class="mb-3 mt-2 text-xs font-medium text-amber-700">⚙️ 高级补帧（需自行安装外部环境）</div>
      <div class="grid grid-cols-2 gap-3">
        <div
          v-for="opt in interpOptions.filter(o => !o.zeroDep && o.value !== 'off')"
          :key="opt.value"
          :class="[
            'rounded-bili border p-4 text-left transition-colors',
            isDisabled(opt.value)
              ? 'border-gray-200 bg-gray-50'
              : settingsStore.settings.interpMode === opt.value
                ? 'border-bili-pink bg-bili-pink-light'
                : 'border-bili-line hover:border-bili-pink',
          ]"
        >
          <div class="font-medium">{{ opt.label }}</div>
          <div class="mt-1 text-xs text-bili-faint">{{ opt.desc }}</div>
          <div v-if="isDisabled(opt.value)" class="mt-2 space-y-2">
            <div class="text-[11px] text-amber-600">
              ⚠️ 依赖缺失
              <span v-if="opt.value === 'svp'">（需 VapourSynth + SVPflow）</span>
              <span v-else-if="opt.value === 'rife'">（需 VapourSynth + vs_rife）</span>
            </div>
            <button
              v-if="opt.value === 'svp'"
              class="w-full rounded bg-bili-pink px-3 py-1.5 text-xs font-medium text-white hover:bg-bili-pink-hover disabled:opacity-50"
              :disabled="installingSvp"
              @click="installSvp"
            >{{ installingSvp ? '打开下载页...' : '📦 一键下载并自动配置' }}</button>
            <button
              v-else-if="opt.value === 'rife'"
              class="w-full rounded bg-bili-pink px-3 py-1.5 text-xs font-medium text-white hover:bg-bili-pink-hover disabled:opacity-50"
              :disabled="installingRife"
              @click="installRife"
            >{{ installingRife ? '打开下载页...' : '📦 一键下载并自动配置' }}</button>
          </div>
          <button
            v-else
            class="mt-2 w-full rounded border border-bili-pink px-3 py-1.5 text-xs font-medium text-bili-pink hover:bg-bili-pink-light"
            :class="{ 'bg-bili-pink text-white hover:bg-bili-pink-hover': settingsStore.settings.interpMode === opt.value }"
            @click="pickInterp(opt.value)"
          >
            {{ settingsStore.settings.interpMode === opt.value ? '✅ 已启用' : '🟢 依赖就绪，点击启用' }}
          </button>
        </div>
      </div>

      <div class="mt-4 flex items-center gap-3">
        <span class="text-sm text-bili-subtext">目标帧率</span>
        <select
          v-model.number="settingsStore.settings.targetFps"
          class="rounded border border-bili-line px-3 py-1.5 text-sm outline-none"
          @change="settingsStore.update({ targetFps: settingsStore.settings.targetFps })"
        >
          <option v-for="f in fpsOptions" :key="f" :value="f">{{ f }} FPS</option>
          <option :value="0">跟随显示器</option>
        </select>
        <span class="text-[11px] text-bili-faint">内置补帧推荐 60FPS；SVP/RIFE 可拉到显示器刷新率</span>
      </div>
    </section>

    <!-- 画质增强（全部 GPU，零外部依赖） -->
    <div class="rounded-bili border border-bili-line bg-bili-bg p-6">
      <h3 class="mb-4 text-base font-semibold">🎨 画质增强（纯 GPU，零 CPU 开销）</h3>
      <div class="mb-3 text-xs text-bili-faint">基于 mpv placebO GLSL shader，首次启用 AI 超分会自动从 GitHub 下载 shader 文件（~几 KB）</div>
      <div class="grid grid-cols-5 gap-2">
        <button
          v-for="opt in qeOptions"
          :key="opt.value"
          :class="[
            'rounded-bili border p-3 text-center transition-colors',
            settingsStore.settings.qualityEnhancer === opt.value
              ? 'border-bili-pink bg-bili-pink-light'
              : 'border-bili-line hover:border-bili-pink',
          ]"
          @click="pickQe(opt.value)"
        >
          <div class="text-xl">{{ opt.icon }}</div>
          <div class="mt-1 text-xs font-medium">{{ opt.label }}</div>
          <div class="mt-0.5 text-[10px] text-bili-faint leading-tight">{{ opt.desc }}</div>
          <div v-if="settingsStore.settings.qualityEnhancer === opt.value" class="mt-1 text-[10px] text-bili-pink">✅ 已启用</div>
        </button>
      </div>
    </div>

    <!-- 外部补帧依赖 -->
    <div
      v-if="deps"
      class="mt-4 rounded bg-amber-50 p-3 text-xs text-amber-700"
    >
      <div class="font-medium">🔧 外部补帧依赖状态</div>
      <div class="mt-1 grid grid-cols-3 gap-1">
        <div>VapourSynth：{{ deps.vapoursynth ? "✅" : "❌ 缺失" }}</div>
          <div>SVPflow：{{ deps.svpflow ? "✅" : "❌ 缺失" }}</div>
          <div>RIFE (vs_rife)：{{ deps.rife ? "✅" : "❌ 缺失" }}</div>
        </div>
        <div class="mt-2 space-y-1 text-[11px] text-amber-700">
          <div v-if="!deps.vapoursynth">
            📌 <b>第一步：安装 VapourSynth</b>（两个方案都需要）<br>
            → 点上方对应卡片的「📦 一键下载并自动配置」，浏览器会打开 VapourSynth 官网<br>
            → 下载安装包（~50MB），双击一路下一步（默认装到 <code>C:\Program Files\VapourSynth</code>）
          </div>
          <div v-if="deps.vapoursynth && !deps.svpflow">
            📌 <b>第二步（SVP）：下载 SVPflow 插件</b><br>
            → 同样由「📦 一键下载」指引到 Release 页面<br>
            → 下载后解压出 <code>svpflow1.dll</code> / <code>svpflow2.dll</code>，拷贝到 <code>C:\Program Files\VapourSynth\vapoursynth64\plugins\</code>
          </div>
          <div v-if="deps.vapoursynth && !deps.rife">
            📌 <b>第二步（RIFE）：下载 vs_rife 插件</b><br>
            → 「📦 一键下载」会打开 GitHub Release<br>
            → 解压 <code>vs_rife.dll</code> + <code>models_rife/</code> 到 VapourSynth plugins 目录
          </div>
          <div v-if="deps.vapoursynth && (deps.svpflow || deps.rife)">
            ✅ 安装完成 → 点下方「重新检测依赖」按钮 → 然后选方案启用
          </div>
        </div>
        <div v-if="deps.message" class="mt-2 text-amber-600">{{ deps.message }}</div>
      <button class="bili-btn-ghost mt-3" :disabled="checking" @click="checkDeps">
        {{ checking ? "检测中..." : "重新检测依赖" }}
      </button>
    </div>

    <!-- 播放器设置 -->
    <section class="mb-8 rounded-bili bg-white p-6 shadow-card">
      <h3 class="mb-4 text-base font-semibold">播放器</h3>
      <div class="flex flex-col gap-4 text-sm">
        <label class="flex items-center justify-between">
          <span class="text-bili-subtext">默认清晰度</span>
          <select
            v-model.number="settingsStore.settings.defaultQuality"
            class="rounded border border-bili-line px-3 py-1.5"
            @change="settingsStore.update({ defaultQuality: settingsStore.settings.defaultQuality })"
          >
            <option :value="127">最高可用（含 8K，需权限）</option>
            <option :value="120">4K 超清</option>
            <option :value="116">1080P60</option>
            <option :value="112">1080P+</option>
            <option :value="80">1080P</option>
            <option :value="64">720P</option>
            <option :value="32">480P</option>
            <option :value="16">360P</option>
          </select>
        </label>
        <label class="flex items-center justify-between">
          <span class="text-bili-subtext">默认音量</span>
          <input
            v-model.number="settingsStore.settings.defaultVolume"
            type="range"
            min="0"
            max="100"
            @change="settingsStore.update({ defaultVolume: settingsStore.settings.defaultVolume })"
          />
        </label>
        <label class="flex items-center justify-between">
          <span class="text-bili-subtext">默认倍速</span>
          <select
            v-model.number="settingsStore.settings.defaultSpeed"
            class="rounded border border-bili-line px-3 py-1.5"
            @change="settingsStore.update({ defaultSpeed: settingsStore.settings.defaultSpeed })"
          >
            <option :value="0.5">0.5x</option>
            <option :value="1">1.0x</option>
            <option :value="1.25">1.25x</option>
            <option :value="1.5">1.5x</option>
            <option :value="2">2.0x</option>
          </select>
        </label>
      </div>
    </section>

    <!-- 弹幕设置 -->
    <section class="rounded-bili bg-white p-6 shadow-card">
      <h3 class="mb-4 text-base font-semibold">弹幕</h3>
      <div class="flex flex-col gap-4 text-sm">
        <label class="flex items-center justify-between">
          <span class="text-bili-subtext">显示弹幕</span>
          <input
            v-model="settingsStore.settings.danmakuEnabled"
            type="checkbox"
            class="h-4 w-4 accent-[#FB7299]"
            @change="settingsStore.update({ danmakuEnabled: settingsStore.settings.danmakuEnabled })"
          />
        </label>
        <label class="flex items-center justify-between">
          <span class="text-bili-subtext">不透明度</span>
          <input
            v-model.number="settingsStore.settings.danmakuOpacity"
            type="range"
            min="0.1"
            max="1"
            step="0.1"
            @change="settingsStore.update({ danmakuOpacity: settingsStore.settings.danmakuOpacity })"
          />
        </label>
        <label class="flex items-center justify-between gap-6">
          <span class="text-bili-subtext">字体大小</span>
          <span class="flex items-center gap-2">
            <input
              v-model.number="settingsStore.settings.danmakuScale"
              type="range"
              min="0.5"
              max="2"
              step="0.1"
              @change="settingsStore.update({ danmakuScale: settingsStore.settings.danmakuScale })"
            />
            <span class="w-10 text-right text-xs text-bili-faint">{{ settingsStore.settings.danmakuScale.toFixed(1) }}x</span>
          </span>
        </label>
        <label class="flex items-center justify-between gap-6">
          <span class="text-bili-subtext">显示密度</span>
          <span class="flex items-center gap-2">
            <input
              v-model.number="settingsStore.settings.danmakuDensity"
              type="range"
              min="10"
              max="100"
              step="10"
              @change="settingsStore.update({ danmakuDensity: settingsStore.settings.danmakuDensity })"
            />
            <span class="w-10 text-right text-xs text-bili-faint">{{ settingsStore.settings.danmakuDensity }}%</span>
          </span>
        </label>
        <label class="flex items-center justify-between gap-6">
          <span class="text-bili-subtext">显示区域</span>
          <span class="flex items-center gap-2">
            <input
              v-model.number="settingsStore.settings.danmakuDisplayArea"
              type="range"
              min="25"
              max="100"
              step="5"
              @change="settingsStore.update({ danmakuDisplayArea: settingsStore.settings.danmakuDisplayArea })"
            />
            <span class="w-10 text-right text-xs text-bili-faint">{{ settingsStore.settings.danmakuDisplayArea }}%</span>
          </span>
        </label>
        <div class="flex items-center justify-between gap-6">
          <span class="text-bili-subtext">屏蔽类型</span>
          <div class="flex flex-wrap justify-end gap-3 text-xs">
            <label v-for="opt in blockTypeOptions" :key="opt.value" class="flex items-center gap-1">
              <input
                :checked="settingsStore.settings.danmakuBlockTypes.includes(opt.value)"
                type="checkbox"
                class="h-4 w-4 accent-[#FB7299]"
                @change="toggleBlockType(opt.value, ($event.target as HTMLInputElement).checked)"
              />
              {{ opt.label }}
            </label>
          </div>
        </div>
        <p class="text-right text-xs text-bili-faint">透明度、字号、密度与屏蔽规则在下次生成或当前播放页停留时自动生效。</p>
      </div>
    </section>
  </div>
</template>
