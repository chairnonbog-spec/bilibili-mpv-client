<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { useRouter } from "vue-router";
import { api } from "@/api";
import { useAuthStore } from "@/stores/auth";
import type { QrLoginState } from "@/types";

const router = useRouter();
const auth = useAuthStore();
const qr = ref<QrLoginState | null>(null);
const timer = ref<number | null>(null);
const countdown = ref(180); // B 站二维码默认 3 分钟有效
const countdownTimer = ref<number | null>(null);
const busy = ref(false);

async function start() {
  stopTimer();
  stopCountdown();
  busy.value = true;
  try {
    qr.value = await api.getLoginQrcode();
    countdown.value = 180;
    startCountdown();
    timer.value = window.setInterval(poll, 2000);
  } finally {
    busy.value = false;
  }
}

function startCountdown() {
  countdownTimer.value = window.setInterval(() => {
    countdown.value -= 1;
    if (countdown.value <= 0) {
      stopCountdown();
      stopTimer();
      if (qr.value) {
        qr.value = { ...qr.value, status: "expired", message: "二维码已过期" };
      }
    }
  }, 1000);
}

function stopCountdown() {
  if (countdownTimer.value !== null) {
    clearInterval(countdownTimer.value);
    countdownTimer.value = null;
  }
}

async function poll() {
  try {
    const state = await api.pollLoginQrcode();
    qr.value = state;
    if (state.status === "success") {
      stopTimer();
      stopCountdown();
      await auth.refresh();
      router.replace({ name: "home" });
    } else if (state.status === "expired" || state.status === "error") {
      stopTimer();
      stopCountdown();
    }
  } catch {
    // 单次轮询失败忽略，下个周期继续
  }
}

function stopTimer() {
  if (timer.value !== null) {
    clearInterval(timer.value);
    timer.value = null;
  }
}

function fmtCountdown(sec: number) {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

onMounted(start);
onUnmounted(() => {
  stopTimer();
  stopCountdown();
});
</script>

<template>
  <div class="flex h-full items-center justify-center">
    <div
      class="flex w-[360px] flex-col items-center rounded-bili bg-white p-8 shadow-card"
    >
      <h2 class="mb-1 text-lg font-bold text-bili-text">扫码登录哔哩哔哩</h2>
      <p class="mb-5 text-xs text-bili-faint">请使用哔哩哔哩客户端扫描二维码</p>

      <div class="relative h-52 w-52 overflow-hidden rounded border border-bili-line bg-white">
        <img
          v-if="qr?.qrcodeUrl && qr.status !== 'expired'"
          :src="qr.qrcodeUrl"
          alt="登录二维码"
          class="h-full w-full object-contain"
        />
        <div
          v-else
          class="flex h-full w-full flex-col items-center justify-center gap-3 text-bili-faint"
        >
          <span>二维码已过期</span>
          <button class="bili-btn-primary" :disabled="busy" @click="start">
            点击刷新
          </button>
        </div>
        <div
          v-if="qr?.qrcodeUrl && qr.status !== 'expired'"
          class="absolute right-1 bottom-1 rounded bg-black/60 px-1.5 py-0.5 text-[11px] text-white"
        >
          {{ fmtCountdown(countdown) }}
        </div>
      </div>

      <div class="mt-4 flex h-5 items-center gap-3 text-sm">
        <span v-if="qr?.status === 'waiting'" class="text-bili-subtext">等待扫码...</span>
        <span v-else-if="qr?.status === 'scanned'" class="text-bili-blue">已扫码，请在手机确认</span>
        <span v-else-if="qr?.status === 'success'" class="text-green-600">登录成功</span>
        <span v-else-if="qr" class="text-bili-pink">{{ qr.message }}</span>
        <button
          v-if="qr?.qrcodeUrl && qr.status !== 'success' && !busy"
          class="ml-auto text-xs text-bili-faint hover:text-bili-pink"
          @click="start"
        >
          刷新
        </button>
      </div>
    </div>
  </div>
</template>
