<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "@/api";
import type { Comment, PlayInfo, VideoDetail } from "@/types";
import { useAuthStore } from "@/stores/auth";
import { useSettingsStore } from "@/stores/settings";
import MpvPlayer from "@/components/player/MpvPlayer.vue";
import VideoCardItem from "@/components/VideoCard.vue";
import BiliImg from "@/components/BiliImg.vue";

const route = useRoute();
const auth = useAuthStore();
const settingsStore = useSettingsStore();

const detail = ref<VideoDetail | null>(null);
const playInfo = ref<PlayInfo | null>(null);
const assText = ref("");
const currentCid = ref(0);
const loading = ref(false);
const error = ref("");
const comments = ref<Comment[]>([]);
const actionMsg = ref("");
const liked = ref(false);
const favored = ref(false);
const watchLater = ref(false);
const downloaded = ref(false);
const disconnected = ref(false);
const unlisteners: UnlistenFn[] = [];
const lastReportProgress = ref(0);
const latestPosition = ref(0);
let lastReportTs = 0;

async function reportProgress(position: number) {
  if (!detail.value) return;
  const now = Date.now();
  // 节流：每 15 秒上报一次，且进度差 ≥ 5 秒
  if (
    now - lastReportTs < 15000 &&
    Math.abs(position - lastReportProgress.value) < 5
  ) {
    return;
  }
  try {
    await api.reportHistory(
      detail.value.aid,
      currentCid.value,
      Math.floor(position)
    );
    lastReportTs = now;
    lastReportProgress.value = position;
  } catch {
    // 静默
  }
}

function flash(msg: string) {
  actionMsg.value = msg;
  setTimeout(() => (actionMsg.value = ""), 2500);
}

function requireLogin(): boolean {
  if (!auth.user?.isLogin) {
    flash("请先登录后再操作");
    return false;
  }
  return true;
}

async function loadComments(aid: number) {
  try {
    comments.value = await api.getComments(aid);
  } catch {
    comments.value = [];
  }
}

async function refreshDetail(bvid: string) {
  try {
    const d = await api.getVideoDetail(bvid);
    if (detail.value) {
      // 只更新互动相关数字，避免触发模板重挂载
      detail.value.like = d.like;
      detail.value.coin = d.coin;
      detail.value.favorite = d.favorite;
    }
  } catch {
    // 静默
  }
}

async function doLike() {
  if (!detail.value) return;
  if (!requireLogin()) return;
  const newState = !liked.value;
  try {
    await api.videoLike(detail.value.aid, newState);
    liked.value = newState;
    flash(newState ? "已点赞" : "已取消点赞");
    await refreshDetail(route.params.bvid as string);
  } catch (e) {
    flash((e as Error).message || "操作失败");
  }
}

async function doCoin() {
  if (!detail.value) return;
  if (!requireLogin()) return;
  try {
    await api.videoCoin(detail.value.aid);
    flash("投币成功（+1）");
    await refreshDetail(route.params.bvid as string);
  } catch (e) {
    flash((e as Error).message || "投币失败");
  }
}

async function doFavorite() {
  if (!detail.value) return;
  if (!requireLogin()) return;
  const newState = !favored.value;
  try {
    await api.videoFavorite(detail.value.aid, newState);
    favored.value = newState;
    flash(newState ? "已收藏" : "已取消收藏");
    await refreshDetail(route.params.bvid as string);
  } catch (e) {
    flash((e as Error).message || "收藏失败");
  }
}

async function refreshWatchLaterStatus() {
  if (!detail.value) return;
  try {
    watchLater.value = await api.isInWatchLater(
      detail.value.bvid,
      currentCid.value || detail.value.cid
    );
  } catch {
    // 静默
  }
}

async function doToggleWatchLater() {
  if (!detail.value) return;
  const bvid = detail.value.bvid;
  const cid = currentCid.value || detail.value.cid;
  try {
    if (watchLater.value) {
      await api.removeWatchLater(bvid, cid);
      watchLater.value = false;
      flash("已从稍后再看移除");
    } else {
      await api.addWatchLater({
        bvid,
        cid,
        aid: detail.value.aid,
        mid: detail.value.mid,
        title: detail.value.title,
        pic: detail.value.pic,
        owner: detail.value.owner,
      });
      watchLater.value = true;
      flash("已加入稍后再看");
    }
  } catch (e) {
    flash((e as Error).message || "操作失败");
  }
}

async function refreshDownloadStatus() {
  if (!detail.value) return;
  try {
    downloaded.value = await api.isDownloaded(
      detail.value.bvid,
      currentCid.value || detail.value.cid
    );
  } catch {}
}

async function doDownload() {
  if (!detail.value || !playInfo.value) return;
  const stream = playInfo.value.streams[playInfo.value.currentQuality];
  if (!stream) {
    flash("当前视频流不可下载");
    return;
  }
  try {
    await api.startDownload({
      bvid: detail.value.bvid,
      cid: currentCid.value || detail.value.cid,
      aid: detail.value.aid,
      mid: detail.value.mid,
      title: detail.value.title,
      pic: detail.value.pic,
      owner: detail.value.owner,
      duration: playInfo.value.duration,
      videoUrl: stream.videoUrl,
      audioUrl: stream.audioUrl,
    });
    flash("下载已开始，可在「我的 → 离线缓存」查看");
    // 稍后刷新状态
    setTimeout(() => refreshDownloadStatus(), 2000);
  } catch (e) {
    flash((e as Error).message || "下载失败");
  }
}

async function loadAll(bvid: string) {
  loading.value = true;
  error.value = "";
  disconnected.value = false;
  try {
    detail.value = await api.getVideoDetail(bvid);
    const queryCid = Number(route.query.cid || 0);
    currentCid.value = detail.value.pages.some((p) => p.cid === queryCid)
      ? queryCid
      : detail.value.cid;
    await loadPlayable(bvid, currentCid.value);
    loadComments(detail.value.aid);
    refreshWatchLaterStatus();
    refreshDownloadStatus();
  } catch (e) {
    error.value = "加载失败：" + (e as Error).message;
  } finally {
    loading.value = false;
  }
}

async function loadPlayable(bvid: string, cid: number) {
  playInfo.value = null;
  const info = await api.getPlayInfo(bvid, cid);
  playInfo.value = info;
  try {
    assText.value = await api.getDanmakuAss(cid, info.duration);
  } catch {
    assText.value = "";
  }
}

async function selectPage(cid: number) {
  currentCid.value = cid;
  latestPosition.value = 0;
  lastReportProgress.value = 0;
  const bvid = route.params.bvid as string;
  await loadPlayable(bvid, cid);
}

onMounted(async () => {
  loadAll(route.params.bvid as string);
  unlisteners.push(
    await listen("player://time-pos", (e) => {
      latestPosition.value = e.payload as number;
      reportProgress(e.payload as number);
    })
  );
  unlisteners.push(
    await listen("player://disconnect", () => {
      disconnected.value = true;
      flash("mpv 已断线，点重试按钮重新加载");
    })
  );
});

onBeforeUnmount(async () => {
  unlisteners.forEach((u) => u());
  // 最后上报一次，确保进度落盘
  try {
    if (detail.value) {
      await api.reportHistory(
        detail.value.aid,
        currentCid.value,
        Math.floor(latestPosition.value || lastReportProgress.value)
      );
    }
  } catch {
    // 静默
  }
});

watch(
  () => route.params.bvid,
  (bvid) => {
    if (typeof bvid === "string") {
      lastReportTs = 0;
      lastReportProgress.value = 0;
      loadAll(bvid);
    }
  }
);
</script>

<template>
  <div class="h-full overflow-y-auto bg-white px-6 py-5">
    <div v-if="loading" class="py-20 text-center text-bili-faint">加载中...</div>
    <div v-else-if="error" class="py-20 text-center text-bili-pink">{{ error }}</div>

    <div v-else-if="detail" class="mx-auto max-w-6xl">
      <div class="grid grid-cols-1 gap-5 lg:grid-cols-[1fr_320px]">
        <!-- 左侧：播放器 + 信息 -->
        <div class="min-w-0">
          <div v-if="disconnected" class="rounded-bili border border-bili-pink bg-bili-pink/5 p-3 text-sm text-bili-pink">
            ⚠️ mpv 播放器已断线，点击下方任意视频/清晰度按钮会自动重连。
          </div>

          <MpvPlayer
            v-if="playInfo"
            :key="currentCid"
            :bvid="(route.params.bvid as string)"
            :cid="currentCid"
            :play-info="playInfo"
            :ass-text="assText"
            :interp-mode="settingsStore.settings.interpMode"
            :danmaku-enabled="settingsStore.settings.danmakuEnabled"
            :video-title="detail.title"
            :video-pic="detail.pic"
            :video-owner="detail.owner"
            :video-aid="detail.aid"
            :video-mid="detail.mid"
          />

          <h1 class="mt-4 text-lg font-bold text-bili-text">{{ detail.title }}</h1>

          <div class="mt-3 flex flex-wrap items-center gap-3 text-sm text-bili-faint">
            <BiliImg :src="detail.face" img-class="h-9 w-9 rounded-full object-cover" />
            <span class="font-medium text-bili-text">{{ detail.owner }}</span>
            <span>▶ {{ detail.views }}</span>
            <span>💬 {{ detail.danmaku }}</span>
            <button
              :class="['bili-btn', liked ? 'bg-bili-pink text-white' : 'bili-btn-ghost']"
              @click="doLike"
            >
              👍 点赞 {{ detail.like }}
            </button>
            <button class="bili-btn-ghost" @click="doCoin">🪙 投币 {{ detail.coin }}</button>
            <button
              :class="['bili-btn', favored ? 'bg-bili-pink text-white' : 'bili-btn-ghost']"
              @click="doFavorite"
            >
              ⭐ 收藏 {{ detail.favorite }}
            </button>
            <button
              :class="['bili-btn', watchLater ? 'bg-bili-pink text-white' : 'bili-btn-ghost']"
              @click="doToggleWatchLater"
            >
              ⏱ {{ watchLater ? "已加入" : "稍后再看" }}
            </button>
            <button
              :class="['bili-btn', downloaded ? 'bg-green-500 text-white' : 'bili-btn-ghost']"
              @click="doDownload"
            >
              💾 {{ downloaded ? "已下载" : "下载" }}
            </button>
            <span class="text-bili-faint">↗ {{ detail.share }}</span>
          </div>
          <div v-if="actionMsg" class="mt-2 text-sm text-bili-pink">{{ actionMsg }}</div>

          <div class="mt-3 rounded-bili bg-white p-4 text-sm text-bili-subtext shadow-card">
            <div class="mb-1 text-xs text-bili-faint">发布于 {{ detail.pubdate }}</div>
            <p class="whitespace-pre-wrap leading-6">{{ detail.desc }}</p>
          </div>

          <!-- 分 P -->
          <div v-if="detail.pages.length > 1" class="mt-4 rounded-bili bg-white p-4 shadow-card">
            <h3 class="mb-3 text-sm font-semibold">分 P（{{ detail.pages.length }}）</h3>
            <div class="flex max-h-56 flex-col gap-1 overflow-y-auto">
              <button
                v-for="p in detail.pages"
                :key="p.cid"
                :class="[
                  'rounded px-3 py-2 text-left text-sm',
                  p.cid === currentCid
                    ? 'bg-bili-pink-light text-bili-pink'
                    : 'text-bili-subtext hover:bg-gray-100',
                ]"
                @click="selectPage(p.cid)"
              >
                P{{ p.page }} {{ p.part }}
                <span class="ml-2 text-xs text-bili-faint">{{ p.duration }}</span>
              </button>
            </div>
          </div>
          <!-- 评论区 -->
          <div class="mt-4 rounded-bili bg-white p-4 shadow-card">
            <h3 class="mb-3 text-sm font-semibold">评论（{{ comments.length }}）</h3>
            <div v-if="comments.length === 0" class="py-6 text-center text-xs text-bili-faint">
              暂无评论
            </div>
            <div v-else class="flex flex-col gap-4">
              <div v-for="c in comments" :key="c.mid + c.content" class="flex gap-3">
                <BiliImg :src="c.avatar" img-class="h-8 w-8 shrink-0 rounded-full object-cover" />
                <div class="min-w-0">
                  <div class="flex items-center gap-2 text-xs text-bili-faint">
                    <span class="font-medium text-bili-subtext">{{ c.name }}</span>
                    <span>{{ c.ctime }}</span>
                    <span>👍 {{ c.like }}</span>
                  </div>
                  <p class="mt-1 text-sm leading-5 text-bili-text">{{ c.content }}</p>
                </div>
              </div>
            </div>
          </div>
        </div>
        <div class="min-w-0">
          <h3 class="mb-3 text-sm font-semibold text-bili-text">相关推荐</h3>
          <div class="flex flex-col gap-2">
            <VideoCardItem v-for="v in detail.recommends" :key="v.bvid" :video="v" variant="row" />
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
