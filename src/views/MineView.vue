<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "@/api";
import type { DownloadItem, DownloadProgress, VideoCard, WatchLaterItem, WatchProgress } from "@/types";
import { useRouter } from "vue-router";
import VideoCardItem from "@/components/VideoCard.vue";
import BiliImg from "@/components/BiliImg.vue";

defineOptions({ name: "MineView" });

const router = useRouter();
const user = ref<{ mid: number; uname: string; face: string } | null>(null);

const activeTab = ref<"history" | "cache" | "favorite" | "later">("history");

// 历史记录（本地）
const allHistory = ref<WatchProgress[]>([]);

// 稍后再看
const watchLaterList = ref<WatchLaterItem[]>([]);

// 离线缓存
const downloads = ref<DownloadItem[]>([]);
const unlisteners: UnlistenFn[] = [];

// 翻页
const PAGE_SIZE = 20;
const pageIdx = ref(0);
const pageCount = computed(() =>
  Math.max(1, Math.ceil(recentHistory.value.length / PAGE_SIZE))
);

// 近两天过滤：updatedAt 是 unix 秒
const TWO_DAYS_SEC = 2 * 86400;
const recentHistory = computed(() => {
  const now = Math.floor(Date.now() / 1000);
  return allHistory.value.filter(
    (h) => h.updatedAt && now - h.updatedAt < TWO_DAYS_SEC
  );
});
const pagedHistory = computed(() => {
  const start = pageIdx.value * PAGE_SIZE;
  return recentHistory.value.slice(start, start + PAGE_SIZE);
});

async function loadUser() {
  try {
    const u = await api.getLoginUser();
    if (u && u.isLogin) user.value = u;
  } catch {}
}
async function loadHistory() {
  try {
    allHistory.value = await api.listWatchProgress();
    pageIdx.value = 0;
  } catch {}
}
async function loadWatchLater() {
  try {
    watchLaterList.value = await api.listWatchLater();
  } catch {}
}
async function removeFromWatchLater(bvid: string, cid: number) {
  try {
    await api.removeWatchLater(bvid, cid);
    await loadWatchLater();
  } catch {}
}
async function loadDownloads() {
  try {
    downloads.value = await api.listDownloads();
  } catch {}
}
async function removeDownload(id: string) {
  try {
    await api.removeDownload(id);
    downloads.value = downloads.value.filter((d) => d.id !== id);
  } catch {}
}

function fmtSize(bytes: number) {
  if (!bytes) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

// 把 WatchProgress 转成 VideoCard（给 VideoCard 组件用）
function toVideoCard(h: WatchProgress): VideoCard {
  return {
    bvid: h.bvid,
    aid: h.aid,
    cid: h.cid,
    title: h.title,
    pic: h.pic,
    owner: h.owner,
    mid: h.mid,
    duration: fmtDuration(h.duration),
    play: "",
    danmaku: "",
    pubdate: fmtAge(h.updatedAt),
    reason: undefined,
  };
}

function fmtDuration(sec: number): string {
  if (!sec || sec <= 0) return "";
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  return `${m}:${String(s).padStart(2, "0")}`;
}

function fmtAge(ts: number): string {
  if (!ts) return "";
  const now = Math.floor(Date.now() / 1000);
  const diff = now - ts;
  if (diff < 3600) return `${Math.max(1, Math.floor(diff / 60))}分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}小时前`;
  return `${Math.floor(diff / 86400)}天前`;
}

function fmtProgress(pos: number, dur: number) {
  if (!dur || dur <= 0 || pos < 5) return "";
  const pct = Math.round((pos / dur) * 100);
  if (pct >= 95) return "已看完";
  const m1 = Math.floor(pos / 60);
  const s1 = Math.floor(pos % 60);
  return `${m1}:${String(s1).padStart(2, "0")} 处离开`;
}

function openUser(mid: number) {
  router.push({ name: "space", params: { mid } });
}

onMounted(async () => {
  loadUser();
  loadHistory();
  loadWatchLater();
  loadDownloads();
  // 监听下载进度事件，实时更新
  unlisteners.push(
    await listen<DownloadProgress>("download://progress", (e) => {
      const p = e.payload;
      const idx = downloads.value.findIndex((d) => d.id === p.id);
      if (idx >= 0) {
        downloads.value[idx].status = p.status;
        downloads.value[idx].videoDownloaded = p.videoDownloaded;
        downloads.value[idx].audioDownloaded = p.audioDownloaded;
        downloads.value[idx].videoSize = p.totalVideo;
        downloads.value[idx].audioSize = p.totalAudio;
        downloads.value[idx].totalSize = p.totalVideo + p.totalAudio;
      } else if (p.status === "done" || p.status === "downloading") {
        // 新下载任务，重新拉一次列表
        loadDownloads();
      }
    })
  );
});

onBeforeUnmount(() => {
  unlisteners.forEach((u) => u());
});
</script>

<template>
  <div class="h-full overflow-y-auto bg-gray-50">
    <!-- 顶部用户卡（跟着内容滚） -->
    <div class="flex items-center gap-4 border-b border-gray-100 bg-white px-6 py-4">
      <BiliImg
        v-if="user"
        :src="user.face"
        alt="avatar"
        img-class="h-16 w-16 cursor-pointer rounded-full border-2 border-bili-pink object-cover hover:opacity-80"
        @click="openUser(user.mid)"
      />
      <div class="flex-1">
        <div v-if="user" class="flex items-center gap-2">
          <span class="text-lg font-semibold text-bili-text">{{ user.uname }}</span>
          <span class="rounded bg-bili-pink-light px-1.5 py-0.5 text-[10px] font-medium text-bili-pink">
            大会员
          </span>
        </div>
        <div v-else class="text-sm text-gray-400">未登录</div>
      </div>
      <button
        v-if="user"
        class="rounded-bili border border-bili-pink px-4 py-1.5 text-sm text-bili-pink hover:bg-bili-pink-light"
      >
        退出登录
      </button>
      <button
        v-else
        class="rounded-bili bg-bili-pink px-4 py-1.5 text-sm text-white hover:bg-bili-pink/90"
        @click="router.push({name:'login'})"
      >
        登录
      </button>
    </div>

    <!-- Tab 栏（也跟着滚） -->
    <div class="flex gap-1 border-b border-gray-100 bg-white px-4">
      <button
        v-for="t in [
          { key: 'history', label: '历史记录' },
          { key: 'later', label: '稍后再看' },
          { key: 'cache', label: '离线缓存' },
          { key: 'favorite', label: '我的收藏', disabled: true },
        ]"
        :key="t.key"
        :disabled="t.disabled"
        :class="[
          'relative px-4 py-3 text-sm transition-colors',
          activeTab === t.key
            ? 'text-bili-pink font-medium'
            : 'text-gray-500 hover:text-bili-text',
          t.disabled ? 'cursor-not-allowed opacity-40' : '',
        ]"
        @click="!t.disabled && (activeTab = t.key as any)"
      >
        {{ t.label }}
        <span
          v-if="activeTab === t.key"
          class="absolute bottom-0 left-1/2 h-0.5 w-5 -translate-x-1/2 rounded-full bg-bili-pink"
        />
      </button>
    </div>

    <!-- 内容区 -->
    <div class="p-6">
      <!-- 历史记录：按卡片格式 + 翻页 -->
      <div v-if="activeTab === 'history'">
        <div class="mb-4 flex items-center justify-between">
          <h2 class="text-base font-bold text-bili-text">
            最近两天的观看记录
            <span class="ml-2 text-xs font-normal text-bili-faint">
              共 {{ recentHistory.length }} 条 · 每页 {{ PAGE_SIZE }} 条
            </span>
          </h2>
          <div v-if="pageCount > 1" class="flex items-center gap-1 text-xs">
            <button
              :disabled="pageIdx === 0"
              class="rounded border px-2 py-1 disabled:opacity-30"
              @click="pageIdx--"
            >上一页</button>
            <span class="px-2 text-gray-500">
              {{ pageIdx + 1 }} / {{ pageCount }}
            </span>
            <button
              :disabled="pageIdx >= pageCount - 1"
              class="rounded border px-2 py-1 disabled:opacity-30"
              @click="pageIdx++"
            >下一页</button>
          </div>
        </div>

        <!-- 用 VideoCard 组件，加进度条 -->
        <div
          v-if="pagedHistory.length > 0"
          class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
        >
          <div
            v-for="h in pagedHistory"
            :key="h.bvid + h.cid"
            class="group cursor-pointer overflow-hidden rounded-bili bg-bili-card shadow-card transition-all hover:shadow-card-hover"
            @click="router.push({name:'video', params:{bvid:h.bvid}})"
          >
            <div class="relative aspect-video overflow-hidden bg-gray-200">
              <BiliImg :src="h.pic" :alt="h.title" img-class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105" />
              <span class="absolute bottom-1 right-1 rounded bg-black/65 px-1.5 py-0.5 text-[11px] text-white">
                {{ fmtDuration(h.duration) }}
              </span>
              <div v-if="h.duration > 0" class="absolute bottom-0 left-0 h-1 w-full bg-white/25">
                <div
                  class="h-full bg-bili-pink"
                  :style="{ width: `${Math.min(100, (h.position / h.duration) * 100)}%` }"
                ></div>
              </div>
            </div>
            <div class="p-2.5">
              <h3 class="line-clamp-2 min-h-[2.5rem] text-sm font-medium leading-5 text-bili-text group-hover:text-bili-pink">
                {{ h.title || h.bvid }}
              </h3>
              <div class="mt-2 flex items-center justify-between text-xs text-bili-faint">
                <span
                  class="truncate cursor-pointer hover:text-bili-pink hover:underline"
                  @click.stop="router.push({name:'space', params:{mid:h.mid}})"
                >UP: {{ h.owner || "未知" }}</span>
              </div>
              <div class="mt-1 flex items-center gap-3 text-xs text-bili-faint">
                <span>{{ fmtAge(h.updatedAt) }}</span>
                <span>{{ fmtProgress(h.position, h.duration) }}</span>
              </div>
            </div>
          </div>
        </div>

        <!-- 空状态 -->
        <div
          v-if="pagedHistory.length === 0"
          class="flex flex-col items-center justify-center py-20 text-gray-400"
        >
          <span class="text-5xl">📭</span>
          <p class="mt-2 text-sm">最近两天没有观看记录</p>
        </div>
      </div>

      <!-- 稍后再看 -->
      <div v-if="activeTab === 'later'">
        <div class="mb-4 flex items-center justify-between">
          <h2 class="text-base font-bold text-bili-text">
            稍后再看
            <span class="ml-2 text-xs font-normal text-bili-faint">
              共 {{ watchLaterList.length }} 条
            </span>
          </h2>
        </div>

        <div
          v-if="watchLaterList.length > 0"
          class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
        >
          <div
            v-for="item in watchLaterList"
            :key="item.bvid + item.cid"
            class="group relative cursor-pointer overflow-hidden rounded-bili bg-bili-card shadow-card transition-all hover:shadow-card-hover"
            @click="router.push({ name: 'video', params: { bvid: item.bvid }, query: { cid: item.cid } })"
          >
            <div class="relative aspect-video overflow-hidden bg-gray-200">
              <BiliImg
                :src="item.pic"
                :alt="item.title"
                img-class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
              />
              <span v-if="item.duration > 0" class="absolute bottom-1 right-1 rounded bg-black/65 px-1.5 py-0.5 text-[11px] text-white">
                {{ fmtDuration(item.duration) }}
              </span>
              <div
                v-if="item.duration > 0 && item.position > 5"
                class="absolute bottom-0 left-0 h-1 w-full bg-white/25"
              >
                <div
                  class="h-full bg-bili-pink"
                  :style="{ width: `${Math.min(100, (item.position / item.duration) * 100)}%` }"
                ></div>
              </div>
            </div>
            <div class="p-2.5">
              <h3 class="line-clamp-2 min-h-[2.5rem] text-sm font-medium leading-5 text-bili-text group-hover:text-bili-pink">
                {{ item.title || item.bvid }}
              </h3>
              <div class="mt-2 flex items-center justify-between text-xs text-bili-faint">
                <span
                  class="truncate cursor-pointer hover:text-bili-pink hover:underline"
                  @click.stop="router.push({ name: 'space', params: { mid: item.mid } })"
                >UP: {{ item.owner || "未知" }}</span>
                <button
                  class="shrink-0 text-bili-faint hover:text-red-500"
                  title="移除"
                  @click.stop="removeFromWatchLater(item.bvid, item.cid)"
                >✕</button>
              </div>
              <div class="mt-1 text-xs text-bili-faint">
                {{ fmtAge(item.addedAt) }}
                <template v-if="item.position > 5 && item.duration > 0">
                  · 看到 {{ fmtProgress(item.position, item.duration) }}
                </template>
              </div>
            </div>
          </div>
        </div>

        <div
          v-if="watchLaterList.length === 0"
          class="flex flex-col items-center justify-center py-20 text-gray-400"
        >
          <span class="text-5xl">⏱</span>
          <p class="mt-2 text-sm">稍后再看列表为空 · 在视频详情页点「稍后再看」添加</p>
        </div>
      </div>

      <!-- 离线缓存 -->
      <div v-if="activeTab === 'cache'">
        <div class="mb-4 flex items-center justify-between">
          <h2 class="text-base font-bold text-bili-text">
            离线缓存
            <span class="ml-2 text-xs font-normal text-bili-faint">
              共 {{ downloads.length }} 条 · 总大小 {{ fmtSize(downloads.reduce((s, d) => s + d.totalSize, 0)) }}
            </span>
          </h2>
          <button
            v-if="downloads.some(d => d.status !== 'done')"
            class="text-xs text-bili-pink hover:underline"
            @click="loadDownloads"
          >刷新</button>
        </div>

        <div
          v-if="downloads.length > 0"
          class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
        >
          <div
            v-for="item in downloads"
            :key="item.id"
            class="group relative overflow-hidden rounded-bili bg-bili-card shadow-card transition-all hover:shadow-card-hover"
            @click="item.status === 'done' && router.push({ name: 'video', params: { bvid: item.bvid }, query: { cid: item.cid } })"
          >
            <div class="relative aspect-video overflow-hidden bg-gray-200">
              <BiliImg
                :src="item.pic"
                :alt="item.title"
                img-class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
              />
              <!-- 状态角标 -->
              <span
                v-if="item.status === 'downloading'"
                class="absolute left-1 top-1 rounded bg-blue-500 px-1.5 py-0.5 text-[10px] font-medium text-white"
              >下载中</span>
              <span
                v-else-if="item.status === 'done'"
                class="absolute left-1 top-1 rounded bg-green-500 px-1.5 py-0.5 text-[10px] font-medium text-white"
              >✓ 已缓存</span>
              <span
                v-else-if="item.status === 'error'"
                class="absolute left-1 top-1 rounded bg-red-500 px-1.5 py-0.5 text-[10px] font-medium text-white"
              >下载失败</span>
              <span
                v-else
                class="absolute left-1 top-1 rounded bg-gray-500 px-1.5 py-0.5 text-[10px] font-medium text-white"
              >等待中</span>

              <!-- 下载进度条 -->
              <div
                v-if="item.status === 'downloading' && item.totalSize > 0"
                class="absolute bottom-0 left-0 h-1.5 w-full bg-white/25"
              >
                <div
                  class="h-full bg-blue-500 transition-all"
                  :style="{ width: `${Math.min(100, ((item.videoDownloaded + item.audioDownloaded) / item.totalSize) * 100)}%` }"
                ></div>
              </div>

              <span v-if="item.duration > 0" class="absolute bottom-1 right-1 rounded bg-black/65 px-1.5 py-0.5 text-[11px] text-white">
                {{ fmtDuration(item.duration) }}
              </span>
            </div>
            <div class="p-2.5">
              <h3 class="line-clamp-2 min-h-[2.5rem] text-sm font-medium leading-5 text-bili-text group-hover:text-bili-pink">
                {{ item.title || item.bvid }}
              </h3>
              <div class="mt-2 flex items-center justify-between text-xs text-bili-faint">
                <span class="truncate">{{ item.owner || "未知" }}</span>
                <button
                  class="shrink-0 text-bili-faint hover:text-red-500"
                  title="删除缓存"
                  @click.stop="removeDownload(item.id)"
                >🗑</button>
              </div>
              <div class="mt-1 text-xs text-bili-faint">
                {{ fmtSize(item.totalSize) }}
                <template v-if="item.status === 'downloading'">
                  · {{ fmtSize(item.videoDownloaded + item.audioDownloaded) }} / {{ fmtSize(item.totalSize) }}
                </template>
                <template v-else-if="item.status === 'error' && item.error">
                  · {{ item.error.slice(0, 40) }}
                </template>
              </div>
            </div>
          </div>
        </div>

        <div
          v-if="downloads.length === 0"
          class="flex flex-col items-center justify-center py-20 text-gray-400"
        >
          <span class="text-5xl">💾</span>
          <p class="mt-2 text-sm">暂无缓存 · 在视频详情页点「下载」添加</p>
        </div>
      </div>

      <!-- 其它 tab 占位 -->
      <div
        v-if="activeTab === 'favorite'"
        class="flex flex-col items-center justify-center py-20 text-gray-400"
      >
        <span class="text-5xl">🚧</span>
        <p class="mt-2 text-sm">功能开发中</p>
      </div>
    </div>
  </div>
</template>
