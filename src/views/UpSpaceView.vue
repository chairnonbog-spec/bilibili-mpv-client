<script setup lang="ts">
import { onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { api } from "@/api";
import type { DynamicItem, UserSpaceInfo, VideoCard } from "@/types";
import VideoCardItem from "@/components/VideoCard.vue";
import BiliImg from "@/components/BiliImg.vue";

defineOptions({ name: "UpSpaceView" });

const route = useRoute();
const router = useRouter();
const mid = ref(0);

const info = ref<UserSpaceInfo | null>(null);
const dynamics = ref<DynamicItem[]>([]);
const videos = ref<VideoCard[]>([]);

// 视频翻页
const PAGE_SIZE = 20;
const videoPage = ref(1); // B 站空间 API pn 从 1 开始
const hasMoreVideos = ref(true);
const loadingVideos = ref(false);

const activeTab = ref<"dynamic" | "video">("video");
const loading = ref(true);
const errMsg = ref("");

async function load() {
  mid.value = Number(route.params.mid) || 0;
  if (!mid.value) {
    errMsg.value = "无效的用户 ID";
    return;
  }
  loading.value = true;
  errMsg.value = "";
  try {
    const [i, d, v] = await Promise.allSettled([
      api.getSpaceInfo(mid.value),
      api.getSpaceDynamics(mid.value),
      api.getSpaceVideos(mid.value, 1),
    ]);
    if (i.status === "fulfilled") info.value = i.value;
    else errMsg.value = "加载用户信息失败";
    if (d.status === "fulfilled") dynamics.value = d.value;
    if (v.status === "fulfilled") {
      videos.value = v.value;
      videoPage.value = 1;
      hasMoreVideos.value = v.value.length >= PAGE_SIZE;
    }
  } catch (e: any) {
    errMsg.value = e?.toString() || "加载失败";
  } finally {
    loading.value = false;
  }
}

async function loadMoreVideos() {
  if (loadingVideos.value || !hasMoreVideos.value) return;
  loadingVideos.value = true;
  try {
    const next = await api.getSpaceVideos(mid.value, videoPage.value + 1);
    if (next.length < PAGE_SIZE) hasMoreVideos.value = false;
    videos.value.push(...next);
    videoPage.value += 1;
  } catch {}
  loadingVideos.value = false;
}

function openVideo(bvid: string) {
  if (bvid) router.push({ name: "video", params: { bvid } });
}

// 路由参数变化时重新 load（点不同 UP 主的空间）
watch(() => route.params.mid, () => {
  info.value = null;
  dynamics.value = [];
  videos.value = [];
  load();
});

onMounted(load);
</script>

<template>
  <div class="h-full overflow-y-auto bg-gray-50">
    <!-- Banner -->
    <div class="relative h-48 w-full overflow-hidden bg-gradient-to-r from-bili-pink/30 via-purple-400/30 to-blue-400/30">
      <BiliImg
        v-if="info?.banner"
        :src="info.banner"
        alt="banner"
        img-class="h-full w-full object-cover opacity-80"
      />
      <button
        class="absolute left-4 top-4 rounded-full bg-black/30 px-3 py-1.5 text-xs text-white hover:bg-black/50"
        @click="router.back()"
      >
        ← 返回
      </button>
    </div>

    <!-- 用户信息条 -->
    <div class="relative -mt-12 px-6 pb-4">
      <div class="flex items-end gap-4">
        <BiliImg
          v-if="info"
          :src="info.face"
          alt="avatar"
          img-class="h-24 w-24 rounded-full border-4 border-white object-cover shadow-md"
        />
        <div class="flex-1 pb-2">
          <div class="flex items-center gap-2">
            <span class="text-xl font-bold text-bili-text">{{ info?.uname }}</span>
            <span
              v-if="info?.level"
              class="rounded bg-bili-pink-light px-1.5 py-0.5 text-[10px] font-medium text-bili-pink"
            >LV{{ info.level }}</span>
            <span
              v-if="info?.official"
              class="rounded bg-yellow-100 px-1.5 py-0.5 text-[10px] text-yellow-700"
            >{{ info.official }}</span>
          </div>
          <p v-if="info?.sign" class="mt-1 text-xs text-gray-500 line-clamp-1">
            {{ info.sign }}
          </p>
        </div>
        <button class="rounded-bili bg-bili-pink px-5 py-1.5 text-sm text-white hover:bg-bili-pink/90">
          + 关注
        </button>
        <button class="rounded-bili border border-gray-200 px-5 py-1.5 text-sm text-gray-700 hover:bg-gray-50">
          发消息
        </button>
      </div>

      <!-- 统计 -->
      <div class="mt-4 flex items-center gap-6 text-sm text-bili-text">
        <span>
          <b class="text-base font-semibold">{{ info?.follower || "--" }}</b>
          <span class="ml-1 text-gray-500">粉丝</span>
        </span>
        <span>
          <b class="text-base font-semibold">{{ info?.likes || "--" }}</b>
          <span class="ml-1 text-gray-500">获赞</span>
        </span>
        <span>
          <b class="text-base font-semibold">{{ info?.videoCount || "--" }}</b>
          <span class="ml-1 text-gray-500">视频</span>
        </span>
      </div>
    </div>

    <!-- Tab 栏 -->
    <div class="flex gap-1 border-t border-b border-gray-100 bg-white px-6">
      <button
        v-for="t in [
          { key: 'video', label: '投稿' },
          { key: 'dynamic', label: '动态' },
        ]"
        :key="t.key"
        :class="[
          'relative px-4 py-3 text-sm transition-colors',
          activeTab === t.key ? 'text-bili-pink font-medium' : 'text-gray-500 hover:text-bili-text',
        ]"
        @click="activeTab = t.key as any"
      >
        {{ t.label }}
        <span
          v-if="activeTab === t.key"
          class="absolute bottom-0 left-1/2 h-0.5 w-5 -translate-x-1/2 rounded-full bg-bili-pink"
        />
      </button>
    </div>

    <!-- 内容区（跟页面一起滚） -->
    <div>
      <!-- 加载中 -->
      <div v-if="loading" class="flex items-center justify-center py-20 text-gray-400">
        加载中...
      </div>

      <!-- 错误 -->
      <div
        v-else-if="errMsg"
        class="flex flex-col items-center justify-center py-20 text-gray-400"
      >
        <span class="text-4xl">😵</span>
        <p class="mt-2 text-sm">{{ errMsg }}</p>
      </div>

      <!-- 投稿网格 -->
      <div v-else-if="activeTab === 'video'" class="p-6">
        <div
          v-if="videos.length > 0"
          class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
        >
          <VideoCardItem v-for="v in videos" :key="v.bvid" :video="v" />
        </div>

        <div
          v-if="videos.length === 0"
          class="flex flex-col items-center justify-center py-16 text-gray-400"
        >
          <span class="text-4xl">📭</span>
          <p class="mt-2 text-sm">还没有投稿</p>
        </div>

        <div v-if="loadingVideos" class="py-4 text-center text-xs text-gray-400">
          加载更多...
        </div>
        <div
          v-else-if="hasMoreVideos && videos.length > 0"
          class="py-4 text-center"
        >
          <button
            class="rounded-bili border border-gray-200 px-6 py-1.5 text-sm text-gray-600 hover:bg-gray-50"
            @click="loadMoreVideos"
          >加载更多</button>
        </div>
      </div>

      <!-- 动态列表 -->
      <div v-else class="space-y-3 p-4">
        <div
          v-for="d in dynamics"
          :key="d.dynamicId"
          class="rounded-bili bg-white p-4 shadow-sm"
        >
          <div class="flex items-center gap-2 text-xs text-gray-500">
            <span class="font-medium text-bili-text">{{ info?.uname }}</span>
            <span>{{ d.pubdateStr }}</span>
          </div>
          <p v-if="d.desc" class="mt-2 text-sm text-bili-text whitespace-pre-wrap">
            {{ d.desc }}
          </p>

          <!-- 视频动态预览卡 -->
          <div
            v-if="d.title"
            class="mt-3 flex gap-3 cursor-pointer rounded-bili bg-gray-50 p-2 hover:bg-gray-100"
            @click="openVideo(d.bvid)"
          >
            <div class="relative h-28 w-44 shrink-0 overflow-hidden rounded bg-gray-200">
              <BiliImg
                :src="d.pic"
                alt="cover"
                img-class="h-full w-full object-cover"
              />
              <span
                v-if="d.duration"
                class="absolute bottom-1 right-1 rounded bg-black/70 px-1 py-0.5 text-[10px] text-white"
              >{{ d.duration }}</span>
            </div>
            <div class="flex-1 py-1">
              <p class="line-clamp-2 text-sm font-medium text-bili-text">
                {{ d.title }}
              </p>
            </div>
          </div>

          <div class="mt-3 flex items-center gap-6 text-xs text-gray-500">
            <span>👍 {{ d.like }}</span>
            <span>💬 {{ d.reply }}</span>
          </div>
        </div>

        <div
          v-if="dynamics.length === 0 && !loading"
          class="flex flex-col items-center justify-center py-16 text-gray-400"
        >
          <span class="text-4xl">📭</span>
          <p class="mt-2 text-sm">还没有动态</p>
        </div>
      </div>
    </div>
  </div>
</template>
