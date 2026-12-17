<script setup lang="ts">
import { ref, computed, onMounted, onBeforeUnmount, onActivated, onDeactivated, nextTick, watch } from "vue";
import { useRouter } from "vue-router";
import { invoke } from "@tauri-apps/api/core";
import { api, playerApi } from "@/api";
import type { PlayInfo, VideoCard } from "@/types";
import { useAuthStore } from "@/stores/auth";
import { useSettingsStore } from "@/stores/settings";
import MpvPlayer from "@/components/player/MpvPlayer.vue";
import BiliImg from "@/components/BiliImg.vue";

// keep-alive 缓存需要显式 name
defineOptions({ name: "FeedsView" });

const router = useRouter();
const auth = useAuthStore();
const settingsStore = useSettingsStore();

// === 数据 ===
const cards = ref<VideoCard[]>([]);
const refreshIdx = ref(0);
const noMore = ref(false);
const loadingMore = ref(false);
const loadError = ref("");

type PlayableState = {
  playInfo: PlayInfo | null;
  assText: string;
  loading: boolean;
  error: string;
};
const playableMap = ref<Map<string, PlayableState>>(new Map());

// === 当前状态 ===
const currentIdx = ref(0);
const actionMsg = ref("");
const playerRef = ref<InstanceType<typeof MpvPlayer> | null>(null);

const activeCard = computed(() => cards.value[currentIdx.value]);
const activeKey = computed(() => activeCard.value
  ? `${activeCard.value.bvid}-${activeCard.value.cid ?? 0}` : "");
const activeState = computed<PlayableState | null>(() =>
  activeKey.value ? playableMap.value.get(activeKey.value) ?? null : null
);
const activePlayInfo = computed(() => {
  const s = activeKey.value ? playableMap.value.get(activeKey.value) : null;
  return s?.playInfo ?? null;
});
const activeAssText = computed(() => {
  const s = activeKey.value ? playableMap.value.get(activeKey.value) : null;
  return s?.assText ?? "";
});

// === 滚动 ===
const scrollContainer = ref<HTMLElement | null>(null);
const cardRefs = ref<HTMLDivElement[]>([]);
let observer: IntersectionObserver | null = null;
let pageLock = false;

function setCardRef(el: HTMLDivElement | null, idx: number) {
  if (el) cardRefs.value[idx] = el;
}

function flash(msg: string) {
  actionMsg.value = msg;
  setTimeout(() => (actionMsg.value = ""), 2000);
}

async function ensurePlayable(card: VideoCard): Promise<PlayableState> {
  const key = `${card.bvid}-${card.cid ?? 0}`;
  const existing = playableMap.value.get(key);
  if (existing && !existing.loading) return existing;
  if (existing && existing.loading) {
    while (playableMap.value.get(key)?.loading) {
      await new Promise((r) => setTimeout(r, 80));
    }
    return playableMap.value.get(key)!;
  }

  playableMap.value.set(key, { playInfo: null, assText: "", loading: true, error: "" });
  let cid = card.cid ?? 0;
  try {
    if (!cid) {
      const detail = await api.getVideoDetail(card.bvid);
      cid = detail.cid;
    }
    const playInfo = await api.getPlayInfo(card.bvid, cid);
    let assText = "";
    try { assText = await api.getDanmakuAss(cid, Math.round(playInfo.duration)); } catch {}
    const st: PlayableState = { playInfo, assText, loading: false, error: "" };
    playableMap.value.set(key, st);
    return st;
  } catch (e) {
    const st: PlayableState = {
      playInfo: null, assText: "", loading: false,
      error: `加载失败：${(e as Error).message || e}`,
    };
    playableMap.value.set(key, st);
    return st;
  }
}

function prefetchAround(idx: number) {
  for (const i of [idx - 1, idx, idx + 1, idx + 2]) {
    if (i >= 0 && i < cards.value.length) {
      ensurePlayable(cards.value[i]).catch(() => {});
    }
  }
}

function detectCurrentIdx() {
  const container = scrollContainer.value;
  if (!container) return;
  const top = container.getBoundingClientRect().top;
  let best = 0, bestDist = Infinity;
  for (let i = 0; i < cardRefs.value.length; i++) {
    const el = cardRefs.value[i];
    if (!el) continue;
    const d = Math.abs(el.getBoundingClientRect().top - top);
    if (d < bestDist) { bestDist = d; best = i; }
  }
  if (best !== currentIdx.value) {
    currentIdx.value = best;
    prefetchAround(best);
  }
}

let scrollRaf = 0;
function onScroll() {
  if (scrollRaf) return;
  scrollRaf = requestAnimationFrame(() => { scrollRaf = 0; detectCurrentIdx(); });
}

async function loadMore(reset = false) {
  if (pageLock) return;
  if (reset) {
    cards.value = [];
    refreshIdx.value = 0;
    noMore.value = false;
    loadError.value = "";
    playableMap.value.clear();
    currentIdx.value = 0;
    cardRefs.value = [];
  }
  if (noMore.value) return;
  pageLock = true;
  loadingMore.value = true;
  try {
    const batch = await api.getRecommend(refreshIdx.value);
    if (batch.length === 0) { noMore.value = true; }
    else { cards.value.push(...batch); refreshIdx.value++; }
  } catch (e) {
    loadError.value = `加载失败：${(e as Error).message || e}`;
  } finally {
    loadingMore.value = false;
    pageLock = false;
    await nextTick();
    const sentinel = document.getElementById("feeds-sentinel");
    if (sentinel && observer) observer.observe(sentinel);
    if (reset && cards.value.length > 0) prefetchAround(0);
  }
}

function goDetailPage(bvid: string) {
  playerApi.pause().catch(() => {});
  router.push({ name: "video", params: { bvid } });
}

function requireLogin(): boolean {
  if (!auth.user?.isLogin) { flash("请先登录后再操作"); return false; }
  return true;
}

async function doLike(card: VideoCard) {
  if (!requireLogin()) return;
  try { await api.videoLike(card.aid, true); flash("👍 已点赞"); }
  catch (e) { flash((e as Error).message || "点赞失败"); }
}
async function doCoin(card: VideoCard) {
  if (!requireLogin()) return;
  try { await api.videoCoin(card.aid); flash("🪙 投币成功"); }
  catch (e) { flash((e as Error).message || "投币失败"); }
}
async function doFavorite(card: VideoCard) {
  if (!requireLogin()) return;
  try { await api.videoFavorite(card.aid, true); flash("⭐ 已收藏"); }
  catch (e) { flash((e as Error).message || "收藏失败"); }
}

let initialized = false;

async function doInit() {
  await settingsStore.load();
  await loadMore(true);
  await nextTick();

  const sentinel = document.getElementById("feeds-sentinel");
  observer = new IntersectionObserver((entries) => {
    for (const e of entries) if (e.isIntersecting) loadMore();
  }, { rootMargin: "600px" });
  if (sentinel) observer.observe(sentinel);

  scrollContainer.value = document.getElementById("feeds-scroll") as HTMLElement;
  const sc = scrollContainer.value;
  if (sc) sc.addEventListener("scroll", onScroll, { passive: true });

  setTimeout(detectCurrentIdx, 200);
  initialized = true;
}

onMounted(() => {
  if (!initialized) doInit();
});

// keep-alive 缓存组件被激活时：恢复滚动位置 + 重绑 scroll + reload 播放器
onActivated(async () => {
  if (!initialized) return;
  const sc = scrollContainer.value;
  if (sc) sc.addEventListener("scroll", onScroll, { passive: true });

  // 直接跳转到离开时的卡片位置（无滚动动画）
  await nextTick();
  if (currentIdx.value > 0 && sc) {
    sc.scrollTop = currentIdx.value * sc.clientHeight;
  }

  // reload mpv（VideoView 已覆盖过 mpv 内容，必须重 load）
  if (playerRef.value && activePlayInfo.value) {
    await playerRef.value.reload();
  }

  // reload 可能触发 resize，再等一帧确保 scroll-snap 对齐
  await nextTick();
  setTimeout(detectCurrentIdx, 150);
});

// keep-alive 缓存组件被停用时：解绑 scroll，暂停播放器，把 mpv HWND 藏到屏幕外
// 关键：不管下一个路由是 video/home/search/settings 都要藏——只有 HomeView/VideoView 自己 mount 时会重新 applyEmbedRect
onDeactivated(() => {
  const sc = scrollContainer.value;
  if (sc) sc.removeEventListener("scroll", onScroll);
  playerApi.pause().catch(() => {});
  // 立刻把 HWND 移到屏幕外，防止浮在其他页面上
  invoke("player_set_embed_rect", { x: -32000, y: -32000, w: 16, h: 16 }).catch(() => {});
});
onBeforeUnmount(() => {
  observer?.disconnect();
  const sc = scrollContainer.value;
  if (sc) sc.removeEventListener("scroll", onScroll);
  invoke("player_set_embed_rect", { x: -32000, y: -32000, w: 16, h: 16 }).catch(() => {});
});


</script>

<template>
  <div class="feeds-page h-full overflow-hidden bg-[#f5f5f5]">
    <!-- scroll-snap 容器：一屏一卡片，占满整个页面 -->
    <div
      id="feeds-scroll"
      class="h-full overflow-y-auto snap-y snap-mandatory"
    >
      <!-- 空状态 -->
      <div
        v-if="cards.length === 0 && !loadingMore && !loadError"
        class="flex h-screen items-center justify-center text-bili-faint"
      >暂无推荐，点击右上角换一批 🔄</div>

      <!-- 视频卡片（一屏一条，严格填满 main 区域） -->
      <div
        v-for="(card, idx) in cards"
        :key="card.bvid + '-' + idx"
        :ref="(el) => setCardRef(el as HTMLDivElement, idx)"
        class="feed-card snap-start flex h-full w-full flex-col overflow-hidden px-3 py-2"
      >
        <!-- 当前卡片：加载并播放 mpv（stretch 模式自适应填满） -->
        <template v-if="idx === currentIdx && activePlayInfo">
          <MpvPlayer
            ref="playerRef"
            :key="activeKey"
            :bvid="card.bvid"
            :cid="card.cid ?? 0"
            :play-info="activePlayInfo"
            :ass-text="activeAssText"
            :interp-mode="settingsStore.settings.interpMode"
            :danmaku-enabled="settingsStore.settings.danmakuEnabled"
            :video-title="card.title"
            :video-pic="card.pic"
            :video-owner="card.owner"
            :video-aid="card.aid"
            :video-mid="card.mid"
            stretch
            show-controls
            disable-auto-pip
            embed-class="relative w-full overflow-hidden rounded-lg bg-black shadow-md"
            class="flex-1 min-h-0"
          />

          <!-- 信息 + 互动行（flex-shrink-0 固定高度，不会被挤掉） -->
          <div class="flex-shrink-0 pt-2">
            <h2 class="line-clamp-2 text-sm font-semibold leading-snug text-bili-text">
              {{ card.title }}
            </h2>
            <div class="mt-1 flex flex-wrap items-center gap-2 text-xs text-bili-faint">
              <button
                class="flex items-center gap-1.5 transition hover:text-bili-pink"
                @click="goDetailPage(card.bvid)"
              >
                <span class="inline-flex h-5 w-5 items-center justify-center rounded-full bg-gradient-to-br from-bili-pink to-purple-500 text-[10px] font-bold text-white">
                  {{ card.owner.charAt(0) }}
                </span>
                <span class="text-bili-subtext">{{ card.owner }}</span>
              </button>
              <span>▶ {{ card.play }}</span>
              <span>💬 {{ card.danmaku }}</span>
              <span>· {{ card.duration }}</span>
              <span v-if="activeState?.error" class="text-bili-pink">{{ activeState.error }}</span>
            </div>

            <!-- 互动按钮 -->
            <div class="mt-1.5 flex flex-wrap items-center gap-1.5 pb-1">
              <button
                class="flex items-center gap-1 rounded-full bg-gray-100 px-2.5 py-1 text-xs text-bili-subtext transition hover:bg-bili-pink-light hover:text-bili-pink"
                @click="doLike(card)"
              >👍 点赞</button>
              <button
                class="flex items-center gap-1 rounded-full bg-gray-100 px-2.5 py-1 text-xs text-bili-subtext transition hover:bg-yellow-50 hover:text-yellow-600"
                @click="doCoin(card)"
              >🪙 投币</button>
              <button
                class="flex items-center gap-1 rounded-full bg-gray-100 px-2.5 py-1 text-xs text-bili-subtext transition hover:bg-orange-50 hover:text-orange-500"
                @click="doFavorite(card)"
              >⭐ 收藏</button>
              <button
                class="flex items-center gap-1 rounded-full bg-gray-100 px-2.5 py-1 text-xs text-bili-subtext transition hover:bg-white hover:text-bili-pink"
                @click="goDetailPage(card.bvid)"
              >💬 评论</button>
              <button
                class="flex items-center gap-1 rounded-full bg-gray-100 px-2.5 py-1 text-xs text-bili-subtext transition hover:bg-white hover:text-bili-pink"
                @click="flash('分享开发中')"
              >↗️ 分享</button>
              <button
                class="ml-auto rounded-full border border-bili-pink px-2.5 py-1 text-xs text-bili-pink transition hover:bg-bili-pink hover:text-white"
                @click="goDetailPage(card.bvid)"
              >详情 →</button>
            </div>
          </div>
        </template>

        <!-- 非当前卡片：封面占位，占满这一屏 -->
        <template v-else>
          <div
            class="relative flex h-full w-full flex-shrink-0 items-center justify-center overflow-hidden rounded-lg bg-black shadow-md"
          >
            <BiliImg
              :src="card.pic"
              alt="cover"
              img-class="h-full w-full object-cover"
            />
            <div class="absolute inset-0 bg-black/20" />
            <div class="absolute inset-0 flex flex-col items-center justify-center gap-3">
              <div
                class="flex h-20 w-20 items-center justify-center rounded-full bg-black/40 text-white/80 backdrop-blur-sm transition hover:bg-bili-pink hover:scale-110"
                @click="scrollContainer?.children[idx]?.scrollIntoView({behavior:'smooth', block:'start'})"
              >
                <svg class="h-10 w-10" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>
              </div>
              <div class="text-center text-white/90">
                <div class="line-clamp-1 px-4 text-sm font-medium drop-shadow">{{ card.title }}</div>
                <div class="mt-1 text-xs opacity-80">{{ card.owner }} · {{ card.play }}</div>
              </div>
            </div>
            <span class="absolute bottom-2 right-2 rounded bg-black/70 px-1.5 py-0.5 text-xs text-white">{{ card.duration }}</span>
            <span v-if="card.reason" class="absolute left-2 top-2 rounded bg-bili-pink/90 px-2 py-0.5 text-xs text-white">{{ card.reason }}</span>
          </div>
        </template>
      </div>

      <!-- sentinel + 底部状态 -->
      <div id="feeds-sentinel" class="flex h-20 items-center justify-center">
        <p v-if="loadingMore" class="flex items-center gap-2 text-sm text-bili-faint">
          <span class="h-4 w-4 animate-spin rounded-full border-2 border-gray-200 border-t-bili-pink" />
          加载中...
        </p>
        <p v-else-if="noMore" class="text-sm text-bili-faint">—— 到底啦，换一批看看 ——</p>
        <p v-else-if="loadError" class="text-sm text-red-500">{{ loadError }}</p>
      </div>
    </div>

    <!-- Toast -->
    <div
      v-if="actionMsg"
      class="pointer-events-none fixed left-1/2 top-20 z-50 -translate-x-1/2 rounded-full bg-black/80 px-4 py-2 text-sm text-white"
    >{{ actionMsg }}</div>
  </div>
</template>

<style scoped>
.feed-card { min-height: 0; }
#feeds-scroll::-webkit-scrollbar { width: 6px; }
#feeds-scroll::-webkit-scrollbar-thumb { background: #e5e7eb; border-radius: 3px; }
</style>
