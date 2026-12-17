<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { playerApi, api } from "@/api";
import type { InterpMode, PlayInfo, SubtitleTrack } from "@/types";
import { useSettingsStore } from "@/stores/settings";

const props = withDefaults(defineProps<{
  bvid: string;
  cid: number;
  playInfo: PlayInfo;
  assText: string;
  interpMode: InterpMode;
  danmakuEnabled: boolean;
  videoTitle?: string;
  videoPic?: string;
  videoOwner?: string;
  videoAid?: number;
  videoMid?: number;
  /** 覆盖 embed div 的 class */
  embedClass?: string;
  /** 是否显示下方控制条与状态条 */
  showControls?: boolean;
  /** 视频拉伸填充父容器（不用 aspect-video，父容器必须是 flex-col） */
  stretch?: boolean;
  /** 禁用自动画中画（详情页独享自动 PiP，FeedsView 等场景传 true） */
  disableAutoPip?: boolean;
}>(), {
  showControls: true,
});

const settingsStore = useSettingsStore();

const playing = ref(false);
const position = ref(0);
const duration = ref(0);
const volume = ref(settingsStore.settings.defaultVolume ?? 80);
const speed = ref(settingsStore.settings.defaultSpeed ?? 1);
const windowMode = ref<"inline" | "pip" | "fullscreen">("inline");
const fullscreen = computed(() => windowMode.value === "fullscreen");
const pipActive = computed(() => windowMode.value === "pip");
const loading = ref(true);
const buffering = ref(false);
const ended = ref(false);
const playError = ref("");
let loadSeq = 0;
let initialResumeChecked = false;
let lastLocalSaveTs = 0;
let currentAssText = props.assText;
const danmakuVisible = ref(true);
const currentQn = ref(0);
const autoQuality = ref(true); // true=自动选最高可用，false=用户手动选
const toast = ref("");
const subtitleVisible = ref(false);
const subtitles = ref<SubtitleTrack[]>([]);
const currentSubUrl = ref("");
const loadingSubs = ref(false);
const SUB_SPEED_OPTS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];
const DANMAKU_BLOCK_OPTIONS: { v: string; label: string }[] = [
  { v: "scroll", label: "滚动" },
  { v: "top", label: "顶部" },
  { v: "bottom", label: "底部" },
  { v: "color", label: "彩色" },
];
const interpLabels: Record<InterpMode, string> = {
  off: "关闭", builtin: "内置", svp: "SVP", rife: "RIFE",
};
const showDanmakuPanel = ref(false);
const showInterpPanel = ref(false);
const showSpeedPanel = ref(false);
const showQualityPanel = ref(false);
const unlisteners: UnlistenFn[] = [];

/** 切清晰度时同步 autoQuality 状态 */
function onManualQuality(qn: number) {
  autoQuality.value = false;
  changeQuality(qn);
}
/** 恢复自动选最优（下次新视频/分 P 生效） */
function onAutoQuality() {
  autoQuality.value = true;
  const availableQn = Object.keys(props.playInfo.streams).map(Number);
  const max = availableQn.sort((a, b) => b - a)[0] ?? props.playInfo.currentQuality;
  changeQuality(max);
}
async function onInterpChange(mode: InterpMode) {
  try {
    await playerApi.setInterp(mode);
    // 同步到持久化设置（设置页打开时也能看到最新值）
    await settingsStore.setInterpMode(mode);
  } catch (e) {
    flash(`补帧切换失败：${(e as Error).message || e}`);
  }
  showInterpPanel.value = false;
}
async function toggleDanmakuBlock(v: string, e: Event) {
  const checked = (e.target as HTMLInputElement).checked;
  const cur = settingsStore.settings.danmakuBlockTypes ?? [];
  const next = checked ? [...new Set([...cur, v])] : cur.filter((x) => x !== v);
  await settingsStore.update({ danmakuBlockTypes: next });
}
async function onDanmakuOpacity(e: Event) {
  const v = Number((e.target as HTMLInputElement).value) / 100;
  await settingsStore.update({ danmakuOpacity: v });
}
async function onDanmakuScale(e: Event) {
  const v = Number((e.target as HTMLInputElement).value);
  await settingsStore.update({ danmakuScale: v });
}
async function onDanmakuDensity(e: Event) {
  const v = Number((e.target as HTMLInputElement).value);
  await settingsStore.update({ danmakuDensity: v });
}
function closePanels(e: MouseEvent) {
  const t = e.target as HTMLElement;
  if (!t.closest(".player-panel-root")) {
    showDanmakuPanel.value = false;
    showInterpPanel.value = false;
    showSpeedPanel.value = false;
    showQualityPanel.value = false;
  }
}
onMounted(() => {
  window.addEventListener("click", closePanels);
});

function flash(msg: string) {
  toast.value = msg;
  setTimeout(() => (toast.value = ""), 2500);
}

// mpv 嵌入矩形
const embedRect = ref<{ x: number; y: number; w: number; h: number } | null>(null);
let resizeObserver: ResizeObserver | null = null;
const embedRef = ref<HTMLElement | null>(null);

function fmt(sec: number): string {
  if (!isFinite(sec) || sec < 0) sec = 0;
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  const mm = String(m).padStart(2, "0");
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** 把 mpv 窗口定位到播放器 div 位置 */
let pipAutoTriggered = false;
let exitPipTimer: number | null = null;
async function applyEmbedRect() {
  if (!embedRef.value) return;
  const rect = embedRef.value.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return; // 还没渲染出来

  const out = rect.bottom <= 0 || rect.right <= 0 || rect.top >= window.innerHeight || rect.left >= window.innerWidth;

  // === 自动进出 PiP（详情页独享，FeedsView 等场景禁用） ===
  if (windowMode.value === "pip") {
    // 滚回视口 → 300ms debounce 后自动切回 inline
    if (!out && playing.value) {
      if (exitPipTimer) clearTimeout(exitPipTimer);
      exitPipTimer = window.setTimeout(async () => {
        if (windowMode.value !== "pip") return; // 已经不在 PiP 了
        if (!pipAutoTriggered) return; // 手动进 PiP 的保留手动出
        await togglePip();
        flash("🎬 视频回到视口，已退出画中画");
      }, 250);
    }
    return; // pip/fullscreen 期间不做 embed_rect
  }

  // === inline 模式 ===
  if (out) {
    // 只在 inline + 正在播放 + 还没自动切过 + 未禁用自动 PiP 时切一次
    if (!props.disableAutoPip && !pipAutoTriggered && playing.value) {
      pipAutoTriggered = true;
      await togglePip();
      flash("🖼️ 视频滚出视口，自动切为画中画");
    }
    return;
  }
  // 滚回视口：重置自动 PiP 开关（下次再滚出还能自动切）
  pipAutoTriggered = false;

  embedRect.value = {
    x: Math.round(rect.left),
    y: Math.round(rect.top),
    w: Math.round(rect.width),
    h: Math.round(rect.height),
  };
  try {
    await invoke("player_set_embed_rect", {
      x: embedRect.value.x,
      y: embedRect.value.y,
      w: embedRect.value.w,
      h: embedRect.value.h,
    });
  } catch (e) {
    // mpv 可能还没启动，忽略
    console.debug("embed_rect invoke failed:", e);
  }
}

/** 离开页面时隐藏视频 HWND */
async function hideEmbed() {
  try {
    await invoke("player_set_embed_rect", { x: -32000, y: -32000, w: 16, h: 16 });
  } catch {
    // ignore
  }
}

async function loadCurrent(preservePause = false) {
  const preferred = currentQn.value || settingsStore.settings.defaultQuality;
  const availableQn = Object.keys(props.playInfo.streams).map(Number);
  const qn = props.playInfo.streams[preferred]
    ? preferred
    : availableQn.sort((a, b) => b - a).find((q) => q <= preferred)
      ?? props.playInfo.currentQuality
      ?? availableQn[0];
  currentQn.value = qn;
  const stream = props.playInfo.streams[qn];
  if (!stream) {
    playError.value = "当前清晰度没有可用的播放地址";
    loading.value = false;
    return;
  }
  const seq = ++loadSeq;
  const wasPlaying = playing.value;
  loading.value = true;
  buffering.value = false;
  ended.value = false;
  playError.value = "";
  // 切清晰度时保留当前进度；首次进入则读取本地续播点。
  let resumeAt = position.value > 5 ? position.value : 0;
  if (!initialResumeChecked) {
    initialResumeChecked = true;
    try {
      const saved = await api.getWatchProgress(props.bvid, props.cid);
      if (saved && saved.position > 5 && saved.position < saved.duration - 5) {
        resumeAt = saved.position;
        flash(`已从 ${fmt(saved.position)} 继续播放`);
      }
    } catch {
      // 本地进度读取失败不影响播放
    }
  }
  // 先定位窗口，再加载（不阻塞 UI）
  applyEmbedRect();
  const assAtStart = currentAssText;
  try {
    await playerApi.load(stream.videoUrl, stream.audioUrl, assAtStart);
    if (seq !== loadSeq) return; // 已切换到其他清晰度/分集
    // 弹幕接口晚于播放器挂载返回：视频加载完成后补挂一次。
    if (!assAtStart && currentAssText) {
      await api.getDanmakuAss(props.cid, Math.round(duration.value || props.playInfo.duration))
        .then(() => playerApi.reloadDanmaku())
        .catch(() => {});
    }
    await playerApi.setVolume(volume.value);
    await playerApi.setSpeed(speed.value);
    await playerApi.toggleDanmaku(danmakuVisible.value);
    try {
      await playerApi.setInterp(props.interpMode);
    } catch (interpErr) {
      flash(`补帧未启用：${(interpErr as Error).message || interpErr}`);
    }
    if (resumeAt > 0) {
      await playerApi.seek(resumeAt);
      position.value = resumeAt;
    }
    // 切清晰度时保留用户原先的暂停状态；首次进入和失败重试默认播放。
    if (preservePause && !wasPlaying) {
      await playerApi.pause().catch(() => {});
      playing.value = false;
    } else {
      await playerApi.play().catch(() => {}); // 显式播，不依赖 mpv 自动 start（可能被 pending pause 覆盖）
      playing.value = true;
    }
    loading.value = false;
    // 切清晰度会 replace 掉字幕轨，按之前选择重新下载并挂到第二轨；
    // 字幕失败不应把已经成功的视频播放标记为失败。
    if (currentSubUrl.value) {
      try {
        await api.loadSubtitleTrack(currentSubUrl.value);
        await api.setSubVisible(subtitleVisible.value);
      } catch (subErr) {
        console.warn("字幕恢复失败：", subErr);
        flash(`字幕恢复失败：${(subErr as Error).message || subErr}`);
      }
    }
  } catch (e) {
    if (seq !== loadSeq) return;
    loading.value = false;
    playError.value = `播放失败：${(e as Error).message || e}`;
    flash(playError.value);
  }
}

async function replay() {
  if (position.value >= duration.value - 1 && duration.value > 0) {
    await playerApi.seek(0).catch(() => {});
  }
  ended.value = false;
  playError.value = "";
  await playerApi.play().catch(() => {});
}

async function togglePlay() {
  if (ended.value) {
    await replay();
  } else if (playing.value) {
    await playerApi.pause();
  } else {
    await playerApi.play();
  }
}

const seeking = ref(false);

async function onSeek(e: Event) {
  const v = Number((e.target as HTMLInputElement).value);
  position.value = v;
  seeking.value = false;
  await playerApi.seek(v);
}

async function onVolume(e: Event) {
  volume.value = Number((e.target as HTMLInputElement).value);
  await playerApi.setVolume(volume.value);
}

async function changeQuality(qn: number) {
  currentQn.value = qn;
  await loadCurrent(true);
}

async function changeSpeed(v: number) {
  speed.value = v;
  await playerApi.setSpeed(v);
}

async function toggleFullscreen() {
  const next = windowMode.value === "fullscreen" ? "inline" : "fullscreen";
  await playerApi.setWindowMode(next === "inline" ? "playing" : next);
  windowMode.value = next;
  if (next === "inline") setTimeout(applyEmbedRect, 120);
}

async function togglePip() {
  const next = windowMode.value === "pip" ? "inline" : "pip";
  await playerApi.setWindowMode(next === "inline" ? "playing" : next);
  windowMode.value = next;
  if (next === "inline") setTimeout(applyEmbedRect, 120);
}

function onKeydown(e: KeyboardEvent) {
  // 输入框/下拉框聚焦时不抢键
  const tag = (e.target as HTMLElement)?.tagName;
  if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
  // 按钮聚焦时，空格/回车应执行按钮自身行为，避免与全局空格暂停重复触发。
  if (tag === "BUTTON" && (e.key === " " || e.key === "Enter")) return;

  if (e.key === "Escape" && windowMode.value !== "inline") {
    windowMode.value = "inline";
    playerApi.setWindowMode("playing").catch(() => {});
    setTimeout(applyEmbedRect, 120);
    return;
  }
  switch (e.key) {
    case " ":
    case "k":
      e.preventDefault();
      togglePlay();
      break;
    case "ArrowLeft":
      e.preventDefault();
      playerApi.seek(Math.max(0, position.value - 5)).catch(() => {});
      break;
    case "ArrowRight":
      e.preventDefault();
      playerApi.seek(position.value + 5).catch(() => {});
      break;
    case "ArrowUp":
      e.preventDefault();
      volume.value = Math.min(100, volume.value + 5);
      playerApi.setVolume(volume.value).catch(() => {});
      break;
    case "ArrowDown":
      e.preventDefault();
      volume.value = Math.max(0, volume.value - 5);
      playerApi.setVolume(volume.value).catch(() => {});
      break;
    case "f":
    case "F":
      toggleFullscreen();
      break;
    case "m":
    case "M":
      if (volume.value > 0) {
        (window as unknown as { __lastVol?: number }).__lastVol = volume.value;
        volume.value = 0;
      } else {
        volume.value = (window as unknown as { __lastVol?: number }).__lastVol ?? 80;
      }
      playerApi.setVolume(volume.value).catch(() => {});
      break;
    default:
      break;
  }
}

async function toggleDanmaku() {
  danmakuVisible.value = !danmakuVisible.value;
  await playerApi.toggleDanmaku(danmakuVisible.value);
}

async function doScreenshot() {
  try {
    const p = await playerApi.screenshot();
    flash(`✅ 截图已保存：${p.split(/[/\\]/).pop()}`);
  } catch (e) {
    flash(`截图失败：${(e as Error).message}`);
  }
}

async function doPip() {
  try {
    await togglePip();
    flash(pipActive.value ? "🖼️ 画中画已开启（再点一次还原）" : "已还原内嵌播放");
  } catch (e) {
    flash(`PiP 失败：${(e as Error).message}`);
  }
}

/** 拉取字幕轨道列表（挂载时一次） */
async function loadSubtitleList() {
  if (!props.bvid || !props.cid) return;
  loadingSubs.value = true;
  try {
    subtitles.value = await api.getSubtitles(props.bvid, props.cid);
  } catch {
    subtitles.value = [];
  } finally {
    loadingSubs.value = false;
  }
}

/** 选择字幕：空 url = 关闭 */
async function changeSubtitle(url: string) {
  currentSubUrl.value = url;
  try {
    await api.loadSubtitleTrack(url);
    if (url) {
      subtitleVisible.value = true;
      flash("字幕已加载");
    } else {
      subtitleVisible.value = false;
    }
  } catch (e) {
    flash(`字幕加载失败：${(e as Error).message || e}`);
  }
}

/** 切换 CC 字幕显隐（不影响弹幕） */
async function toggleSubtitle() {
  if (!currentSubUrl.value) {
    if (subtitles.value.length > 0) {
      await changeSubtitle(subtitles.value[0].subtitleUrl);
    } else {
      flash(loadingSubs.value ? "字幕加载中..." : "该视频没有可用 CC 字幕");
    }
    return;
  }
  subtitleVisible.value = !subtitleVisible.value;
  await api.setSubVisible(subtitleVisible.value).catch(() => {});
}

onMounted(async () => {
  duration.value = props.playInfo.duration;
  danmakuVisible.value = props.danmakuEnabled;
  await settingsStore.load();
  volume.value = settingsStore.settings.defaultVolume;
  speed.value = settingsStore.settings.defaultSpeed;

  // 1) 先启动加载与定位，绝不 await 事件监听（listen 的 IPC 可能挂起，
  //    之前正是它阻塞了 loadCurrent，导致一直"加载中"）
  applyEmbedRect();
  loadCurrent();
  loadSubtitleList();

  // 2) 事件监听并行注册，失败不影响播放
  listen<number>("player://time-pos", (e) => {
    if (!seeking.value) position.value = e.payload;
    if (e.payload > 0.2 && ended.value) ended.value = false;
    const now = Date.now();
    if (now - lastLocalSaveTs > 10000 && e.payload > 5) {
      lastLocalSaveTs = now;
      api.saveWatchProgress(props.bvid, props.cid, e.payload, duration.value, {
        aid: props.videoAid,
        mid: props.videoMid,
        title: props.videoTitle,
        pic: props.videoPic,
        owner: props.videoOwner,
      }).catch(() => {});
    }
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<boolean>("player://pause", (e) => (playing.value = !e.payload))
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<number>("player://duration", (e) => {
    if (e.payload > 0) duration.value = e.payload;
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<boolean>("player://buffering", (e) => {
    buffering.value = e.payload;
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<boolean>("player://eof", (e) => {
    if (!e.payload) return;
    ended.value = true;
    playing.value = false;
    loading.value = false;
    buffering.value = false;
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<{ reason: number; error: number }>("mpv://end-file", (e) => {
    // reason: 0=EOF, 2=STOP(切集/替换), 3=QUIT, 4=ERROR, 5=REDIRECT
    if (e.payload.reason === 4) {
      playError.value = `播放中断（mpv 错误码 ${e.payload.error}），请重试或切换清晰度`;
      loading.value = false;
      buffering.value = false;
      flash(playError.value);
    }
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen<string>("player://window-mode", (e) => {
    if (e.payload === "inline" || e.payload === "pip" || e.payload === "fullscreen") {
      windowMode.value = e.payload;
      if (e.payload === "inline") setTimeout(applyEmbedRect, 120);
    }
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});
  listen("mpv-embed-ready", () => {
    applyEmbedRect();
    setTimeout(applyEmbedRect, 300);
  })
    .then((u) => unlisteners.push(u))
    .catch(() => {});

  // 3) ResizeObserver：div 大小变化 → mpv 跟随
  if (typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => applyEmbedRect());
    if (embedRef.value) resizeObserver.observe(embedRef.value);
  }

  // 3.5) 滚动也必须驱动位置更新：getBoundingClientRect() 会变，但 ResizeObserver
  // 只在尺寸变化时触发。监听 wheel / touchmove / scroll（最近的可滚祖先）。
  let rafPending = false;
  const onScrollAny = () => {
    if (rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => {
      rafPending = false;
      applyEmbedRect();
    });
  };
  // 鼠标滚轮 / 触摸滑动 → window 上 capture 到
  window.addEventListener("wheel", onScrollAny, { passive: true, capture: true });
  window.addEventListener("touchmove", onScrollAny, { passive: true, capture: true });
  // 最近的 overflow-y:auto 祖先（VideoView 的滚动容器）
  let scrollAncestor: HTMLElement | null = null;
  for (let el = embedRef.value?.parentElement; el; el = el.parentElement) {
    const st = getComputedStyle(el);
    if (/(auto|scroll|overlay)/.test(st.overflowY)) {
      scrollAncestor = el;
      break;
    }
  }
  scrollAncestor?.addEventListener("scroll", onScrollAny, { passive: true });
  // window/body 自身滚动（万一用到）
  window.addEventListener("scroll", onScrollAny, { passive: true });
  // 清理函数：unlisteners 数组统一收
  unlisteners.push(() => {
    window.removeEventListener("wheel", onScrollAny, true);
    window.removeEventListener("touchmove", onScrollAny, true);
    window.removeEventListener("scroll", onScrollAny);
    scrollAncestor?.removeEventListener("scroll", onScrollAny);
  });

  // window resize 也驱动
  const onWinResize = () => applyEmbedRect();
  window.addEventListener("resize", onWinResize);
  window.addEventListener("keydown", onKeydown);
  unlisteners.push(() => window.removeEventListener("resize", onWinResize));
  unlisteners.push(() => window.removeEventListener("keydown", onKeydown));

  // 滚动时视频 HWND 必须跟随（滚动容器是 <main>）
  const scrollParent = embedRef.value?.closest("main") ?? window;
  scrollParent.addEventListener("scroll", applyEmbedRect, { passive: true });
  unlisteners.push(() => scrollParent.removeEventListener("scroll", applyEmbedRect));

  // 多次校准位置，覆盖布局/图片加载导致的位移
  setTimeout(applyEmbedRect, 100);
  setTimeout(applyEmbedRect, 600);
  setTimeout(applyEmbedRect, 1500);
});

onBeforeUnmount(() => {
  unlisteners.forEach((u) => u());
  if (resizeObserver) resizeObserver.disconnect();
  // 离开播放器页面：保存本地续播点，再把 mpv HWND 彻底收掉
  // 注意：不要先调 setWindowMode("idle")——那会 exit_to_inline() →
  // attach_child() + set_child_rect 带 SW_SHOW，把 host 又拉出来，
  // 跟 hide_child 打架。现在 hide_child 内部已经能处理顶层模式退出 + pause + hide。
  loadSeq++; // 使尚未完成的 loadCurrent 失效，避免旧分集恢复字幕
  pipAutoTriggered = false;
  if (exitPipTimer) { clearTimeout(exitPipTimer); exitPipTimer = null; }
  if (position.value > 5) {
    api.saveWatchProgress(props.bvid, props.cid, position.value, duration.value, {
      aid: props.videoAid,
      mid: props.videoMid,
      title: props.videoTitle,
      pic: props.videoPic,
      owner: props.videoOwner,
    }).catch(() => {});
  }
  hideEmbed();
});

watch(
  () => props.assText,
  async (text, oldText) => {
    currentAssText = text;
    // 首次弹幕文本晚到时，若视频已经加载完成，先写新 ASS 再热替换弹幕轨。
    if (text && !oldText && !loading.value && !playError.value) {
      await api.getDanmakuAss(props.cid, Math.round(duration.value || props.playInfo.duration))
        .then(() => playerApi.reloadDanmaku())
        .catch(() => {});
    }
  }
);

let danmakuReloadTimer: ReturnType<typeof setTimeout> | null = null;
watch(
  () => [
    settingsStore.settings.danmakuOpacity,
    settingsStore.settings.danmakuScale,
    settingsStore.settings.danmakuDensity,
    settingsStore.settings.danmakuBlockTypes,
  ],
  () => {
    if (danmakuReloadTimer) clearTimeout(danmakuReloadTimer);
    danmakuReloadTimer = setTimeout(async () => {
      try {
        currentAssText = await api.getDanmakuAss(
          props.cid,
          Math.round(duration.value || props.playInfo.duration)
        );
        if (currentAssText) await playerApi.reloadDanmaku();
      } catch {
        // 设置变化时重新生成失败则保留当前弹幕
      }
    }, 400);
  },
  { deep: true }
);

watch(
  () => props.interpMode,
  async (m) => {
    try {
      await playerApi.setInterp(m);
    } catch (e) {
      flash(`补帧切换失败：${(e as Error).message || e}`);
    }
  }
);

/** 切换视频源（bvid/cid/playInfo 变化）→ 重新加载播放器 */
watch(
  () => [props.bvid, props.cid, props.playInfo],
  async () => {
    await forceReload();
  }
);

/** 暴露给父组件的手动重载接口（keep-alive activated 场景） */
async function forceReload() {
  // 1) 强制 Rust 端把 HWND 从 PiP/隐藏态拉回 inline + 重新 attach 到 Tauri window
  //    exit_to_inline() 内部会 attach_child + SetWindowPos(SW_SHOW)
  windowMode.value = "inline";
  await playerApi.setWindowMode("playing").catch(() => {});
  // 2) 重新定位 HWND 到当前 embed div
  await applyEmbedRect();
  // 3) 重新加载视频（VideoView 之前 load 过别的流，必须重 load）
  await loadCurrent();
  await loadSubtitleList();
}

defineExpose({ reload: forceReload });
</script>

<template>
  <div :class="stretch ? 'flex h-full w-full flex-col' : 'w-full'">
    <!-- 视频区域：libmpv child HWND 精确盖在这里 -->
    <div
      ref="embedRef"
      id="mpv-embed"
      :class="[
        embedClass || 'relative aspect-video w-full overflow-hidden rounded-bili bg-black',
        stretch ? 'flex-1 min-h-0' : '',
      ].join(' ')"
    >
      <!-- 原生 child HWND 位于 WebView 之上，视频区内不能放提示或遮罩；
           所有反馈统一放到视频下方。 -->
    </div>

    <!-- 播放状态条：位于视频下方，避免被原生 HWND 遮挡 -->
    <div
      v-if="showControls !== false && (playError || ended || ((loading || buffering) && !playError))"
      :class="[
        'mt-2 flex flex-wrap items-center gap-3 rounded-bili bg-[#1b1b1b] px-4 py-2 text-sm text-white/85',
        stretch ? 'flex-shrink-0' : '',
      ].join(' ')"
    >
      <template v-if="playError">
        <span class="text-[#ff9bab]">{{ playError }}</span>
        <button class="rounded bg-bili-pink px-3 py-1 text-xs text-white" @click="loadCurrent(false)">重试</button>
      </template>
      <template v-else-if="ended">
        <span>本集播放完毕</span>
        <button class="rounded bg-bili-pink px-3 py-1 text-xs text-white" @click="replay">↻ 重新播放</button>
      </template>
      <template v-else>
        <span class="h-4 w-4 animate-spin rounded-full border-2 border-white/25 border-t-bili-pink"></span>
        <span>{{ buffering ? "缓冲中..." : "视频加载中..." }}</span>
      </template>
    </div>

    <!-- 控制条：独立在视频下方，避免被原生 child HWND 遮挡 -->
    <div
      v-if="showControls !== false"
      :class="[
        'mt-2 rounded-bili bg-[#1b1b1b] px-4 py-2 text-white',
        stretch ? 'flex-shrink-0' : '',
      ].join(' ')"
    >
      <div v-if="toast" class="mb-1 text-xs text-bili-pink">{{ toast }}</div>
      <input
        type="range"
        min="0"
        :max="duration || 0"
        :value="position"
        step="0.1"
        class="w-full accent-[#FB7299]"
        @pointerdown="seeking = true"
        @input="position = Number(($event.target as HTMLInputElement).value)"
        @change="onSeek"
      />
      <div class="mt-1 flex flex-wrap items-center gap-3 text-sm">
        <button class="text-lg" @click="togglePlay">{{ playing ? "⏸" : "▶" }}</button>
        <span class="tabular-nums text-xs"
          >{{ fmt(position) }} / {{ fmt(duration) }}</span
        >

        <div class="flex items-center gap-1">
          <span>🔊</span>
          <input
            type="range"
            min="0"
            max="100"
            :value="volume"
            class="w-20 accent-[#FB7299]"
            @input="onVolume"
          />
        </div>

        <!-- 倍速：自定义深色下拉 -->
        <div class="player-panel-root relative">
          <button
            :class="['rounded px-1.5 py-0.5 text-xs', showSpeedPanel ? 'bg-white/20 text-white' : 'bg-white/10 text-white/80 hover:text-white']"
            @click.stop="showSpeedPanel = !showSpeedPanel; showInterpPanel = false; showDanmakuPanel = false; showQualityPanel = false"
          >{{ speed }}x ▾</button>
          <div
            v-if="showSpeedPanel"
            class="absolute left-0 top-full z-20 mt-1 w-20 rounded-lg border border-white/10 bg-[#232323] p-1 text-xs text-white shadow-xl"
          >
            <button
              v-for="s in SUB_SPEED_OPTS"
              :key="s"
              :class="['block w-full rounded px-2 py-1 text-left hover:bg-white/10', speed === s ? 'text-bili-pink' : 'text-white/80']"
              @click="changeSpeed(s); showSpeedPanel = false"
            >{{ s }}x</button>
          </div>
        </div>

        <button class="text-xs hover:text-bili-pink" @click="doScreenshot">📸</button>
        <button
          :class="['text-xs hover:text-bili-pink', pipActive ? 'text-bili-pink' : '']"
          title="画中画 / 还原"
          @click="doPip"
        >
          🖼️
        </button>

        <button
          :class="['text-xs', subtitleVisible ? 'text-bili-pink' : 'text-white/60']"
          @click="toggleSubtitle"
          title="显示/隐藏 CC 字幕"
        >
          字幕
        </button>
        <select
          v-if="subtitles.length > 0"
          :value="currentSubUrl"
          class="max-w-[130px] rounded bg-white/10 px-1 py-0.5 text-xs outline-none"
          title="选择 CC 字幕轨道"
          @change="changeSubtitle(($event.target as HTMLSelectElement).value)"
        >
          <option value="">关闭字幕</option>
          <option v-for="s in subtitles" :key="s.id" :value="s.subtitleUrl">
            {{ s.lanDoc }}
          </option>
        </select>

        <button :class="['text-xs', danmakuVisible ? 'text-bili-pink' : 'text-white/60']" @click="toggleDanmaku">
          弹幕 {{ danmakuVisible ? "开" : "关" }}
        </button>

        <!-- 清晰度：自动按钮 + 自定义深色下拉 -->
        <button
          :class="['rounded px-1.5 py-0.5 text-xs', autoQuality ? 'bg-bili-pink text-white' : 'bg-white/10 text-white/60 hover:text-white']"
          :title="'自动选最高可用（当前 qn=' + currentQn + '）'"
          @click="onAutoQuality"
        >自动</button>
        <div class="player-panel-root relative">
          <button
            :class="['rounded px-1.5 py-0.5 text-xs', showQualityPanel ? 'bg-white/20 text-white' : 'bg-white/10 text-white/80 hover:text-white']"
            @click.stop="showQualityPanel = !showQualityPanel; showSpeedPanel = false; showInterpPanel = false; showDanmakuPanel = false"
          >{{ playInfo.streams[currentQn]?.qualityName || '清晰度' }} ▾</button>
          <div
            v-if="showQualityPanel"
            class="absolute left-0 top-full z-20 mt-1 w-36 rounded-lg border border-white/10 bg-[#232323] p-1 text-xs text-white shadow-xl"
          >
            <button
              v-for="q in playInfo.acceptQualities"
              :key="q.qn"
              :class="['block w-full rounded px-2 py-1 text-left hover:bg-white/10', currentQn === q.qn ? 'text-bili-pink' : 'text-white/80']"
              @click="onManualQuality(q.qn); showQualityPanel = false"
            >{{ q.name }}</button>
          </div>
        </div>

        <!-- 补帧：点击弹出下拉菜单 -->
        <div class="player-panel-root relative">
          <button
            :class="['rounded px-2 py-0.5 text-[11px]', interpMode !== 'off' ? 'bg-bili-pink/80 text-white' : 'bg-white/10 text-white/60 hover:text-white']"
            @click.stop="showInterpPanel = !showInterpPanel; showDanmakuPanel = false"
          >补帧: {{ interpLabels[interpMode] || interpMode }} ▾</button>
          <div
            v-if="showInterpPanel"
            class="absolute left-0 top-full z-20 mt-1 w-40 rounded-lg border border-white/10 bg-[#232323] p-1 text-xs text-white shadow-xl"
          >
            <button
              v-for="(_, m) in interpLabels"
              :key="m"
              :class="['block w-full rounded px-2 py-1 text-left hover:bg-white/10', interpMode === m ? 'bg-bili-pink/20 text-bili-pink' : '']"
              @click="onInterpChange(m)"
            >{{ interpLabels[m] }}</button>
          </div>
        </div>

        <!-- 弹幕：开关按钮 + ⚙️ 设置面板 -->
        <button :class="['text-xs', danmakuVisible ? 'text-bili-pink' : 'text-white/60']" @click="toggleDanmaku">
          弹幕 {{ danmakuVisible ? "开" : "关" }}
        </button>
        <div class="player-panel-root relative">
          <button
            class="text-xs text-white/60 hover:text-white"
            :title="'弹幕设置（不透明度、字号、密度、屏蔽）'"
            @click.stop="showDanmakuPanel = !showDanmakuPanel; showInterpPanel = false"
          >⚙️</button>
          <div
            v-if="showDanmakuPanel"
            class="absolute left-0 top-full z-20 mt-1 w-64 rounded-lg border border-white/10 bg-[#232323] p-3 text-xs text-white shadow-xl"
          >
            <div class="mb-2 text-sm font-medium">弹幕设置</div>

            <label class="mb-2 block">
              <div class="mb-1 flex items-center justify-between text-white/70">
                <span>不透明度</span>
                <span>{{ Math.round((settingsStore.settings.danmakuOpacity ?? 1) * 100) }}%</span>
              </div>
              <input
                type="range"
                min="10"
                max="100"
                :value="Math.round((settingsStore.settings.danmakuOpacity ?? 1) * 100)"
                class="w-full accent-[#FB7299]"
                @input="onDanmakuOpacity"
              />
            </label>

            <label class="mb-2 block">
              <div class="mb-1 flex items-center justify-between text-white/70">
                <span>字号</span>
                <span>{{ (settingsStore.settings.danmakuScale ?? 1).toFixed(1) }}x</span>
              </div>
              <input
                type="range"
                min="0.5"
                max="2"
                step="0.1"
                :value="settingsStore.settings.danmakuScale ?? 1"
                class="w-full accent-[#FB7299]"
                @input="onDanmakuScale"
              />
            </label>

            <label class="mb-3 block">
              <div class="mb-1 flex items-center justify-between text-white/70">
                <span>密度</span>
                <span>{{ settingsStore.settings.danmakuDensity ?? 100 }}%</span>
              </div>
              <input
                type="range"
                min="10"
                max="100"
                :value="settingsStore.settings.danmakuDensity ?? 100"
                class="w-full accent-[#FB7299]"
                @input="onDanmakuDensity"
              />
            </label>

            <div class="mb-1 text-white/70">屏蔽类型</div>
            <div class="grid grid-cols-2 gap-1">
              <label
                v-for="o in DANMAKU_BLOCK_OPTIONS"
                :key="o.v"
                class="flex cursor-pointer items-center gap-1 rounded bg-white/5 px-2 py-1 hover:bg-white/10"
              >
                <input
                  type="checkbox"
                  :checked="(settingsStore.settings.danmakuBlockTypes ?? []).includes(o.v)"
                  class="accent-[#FB7299]"
                  @change="toggleDanmakuBlock(o.v, $event)"
                />
                <span>{{ o.label }}</span>
              </label>
            </div>
          </div>
        </div>

        <button class="ml-auto" :title="fullscreen ? '退出全屏 (Esc)' : '全屏 (F)'" @click="toggleFullscreen">
          {{ fullscreen ? "🗗" : "⛶" }}
        </button>
      </div>
    </div>
  </div>
</template>
