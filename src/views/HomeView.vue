<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { api } from "@/api";
import type { VideoCard, WatchProgress } from "@/types";
import VideoCardItem from "@/components/VideoCard.vue";
import BiliImg from "@/components/BiliImg.vue";

const router = useRouter();
const videos = ref<VideoCard[]>([]);
const progressList = ref<WatchProgress[]>([]);
const loading = ref(false);
const refreshIndex = ref(0);
const error = ref("");

async function loadProgress() {
  try {
    progressList.value = await api.listWatchProgress();
  } catch {
    progressList.value = [];
  }
}

function openProgress(p: WatchProgress) {
  router.push({ name: "video", params: { bvid: p.bvid }, query: { cid: String(p.cid) } });
}

async function removeProgress(p: WatchProgress, e: MouseEvent) {
  e.stopPropagation();
  await api.removeWatchProgress(p.bvid, p.cid).catch(() => {});
  await loadProgress();
}

function progressPercent(p: WatchProgress): number {
  if (!p.duration || p.duration <= 0) return 0;
  return Math.min(100, Math.max(0, (p.position / p.duration) * 100));
}

function fmtPosition(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${String(s).padStart(2, "0")}`;
}

async function loadMore() {
  if (loading.value) return;
  loading.value = true;
  error.value = "";
  try {
    const list = await api.getRecommend(refreshIndex.value);
    videos.value.push(...list);
    refreshIndex.value += 1;
  } catch (e) {
    error.value = "推荐加载失败：" + (e as Error).message;
  } finally {
    loading.value = false;
  }
}

function onScroll(e: Event) {
  const el = e.target as HTMLElement;
  if (el.scrollHeight - el.scrollTop - el.clientHeight < 300) {
    loadMore();
  }
}

onMounted(() => {
  loadMore();
  loadProgress();
});
</script>

<template>
  <div class="h-full overflow-y-auto px-6 py-5" @scroll="onScroll">
    <section v-if="progressList.length > 0" class="mb-7">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-lg font-bold text-bili-text">继续观看</h2>
        <span class="text-xs text-bili-faint">本地记录，无需登录</span>
      </div>
      <div class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5">
        <div
          v-for="p in progressList.slice(0, 5)"
          :key="`${p.bvid}-${p.cid}`"
          class="group cursor-pointer overflow-hidden rounded-bili bg-bili-card shadow-card transition-all hover:shadow-card-hover"
          @click="openProgress(p)"
        >
          <div class="relative aspect-video overflow-hidden bg-gray-200">
            <BiliImg :src="p.pic" :alt="p.title" img-class="h-full w-full object-cover" />
            <span class="absolute bottom-1 right-1 rounded bg-black/65 px-1.5 py-0.5 text-[11px] text-white">
              {{ fmtPosition(p.position) }}
            </span>
            <button
              class="absolute right-1 top-1 rounded bg-black/60 px-1.5 py-0.5 text-xs text-white opacity-0 transition-opacity group-hover:opacity-100"
              title="删除这条观看记录"
              @click="removeProgress(p, $event)"
            >×</button>
            <div class="absolute bottom-0 left-0 h-1 w-full bg-white/25">
              <div class="h-full bg-bili-pink" :style="{ width: `${progressPercent(p)}%` }"></div>
            </div>
          </div>
          <div class="p-2.5">
            <h3 class="line-clamp-2 min-h-[2.5rem] text-sm font-medium leading-5 text-bili-text group-hover:text-bili-pink">
              {{ p.title || p.bvid }}
            </h3>
            <div class="mt-1 truncate text-xs text-bili-faint">UP: {{ p.owner || "未知" }}</div>
          </div>
        </div>
      </div>
    </section>

    <h2 class="mb-4 text-xl font-bold text-bili-text">推荐视频</h2>
    <div
      class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
    >
      <VideoCardItem v-for="v in videos" :key="v.bvid" :video="v" />
    </div>
    <div v-if="loading" class="py-6 text-center text-sm text-bili-faint">
      加载中...
    </div>
    <div v-if="error" class="py-6 text-center text-sm text-bili-pink">
      {{ error }}
      <button class="bili-btn-ghost ml-2" @click="loadMore">重试</button>
    </div>
    <div
      v-if="!loading && !error && videos.length === 0"
      class="py-20 text-center text-bili-faint"
    >
      暂无推荐内容
    </div>
  </div>
</template>
