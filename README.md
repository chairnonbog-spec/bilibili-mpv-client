# bilibili-mpv-client

B 站第三方桌面客户端（Windows）。**Tauri 2 + Rust + Vue 3 + TypeScript + mpv（libmpv HWND 内嵌）**，目标是做一个能刷推荐流、看视频/弹幕、管理播放历史与离线缓存的轻量客户端。

> ⚠️ 本项目仅供学习与技术研究。所有视频/图片/接口数据来自 Bilibili，版权归原作者及哔哩哔哩所有；请遵守 B 站用户协议，勿用于商业用途。

---

## 目录

- [功能现状](#功能现状)
- [技术栈](#技术栈)
- [目录结构](#目录结构)
- [环境准备](#环境准备)
- [快速开始](#快速开始)
- [构建与发布](#构建与发布)
- [运行时数据位置](#运行时数据位置)
- [核心架构（继续开发必读）](#核心架构继续开发必读)
- [Tauri Commands 清单](#tauri-commands-清单)
- [前端路由](#前端路由)
- [已知问题与 TODO](#已知问题与-todo)
- [常见坑与排查](#常见坑与排查)
- [Git LFS 说明](#git-lfs-说明)

---

## 功能现状

| 模块 | 状态 | 说明 |
|---|---|---|
| 扫码登录 | ✅ | 二维码生成 + 轮询登录状态，Cookie 持久化 |
| 首页推荐 | ✅ | B 站 WBI 推荐流，卡片网格，继续观看（前 5 条） |
| 精选（沉浸式刷视频） | ✅ | 抖音式纵向 scroll-snap + mpv 自动播放，keep-alive 返回不刷新/不黑屏/不弹画中画 |
| 搜索 | ✅ | 视频搜索 + 结果网格 |
| 视频详情/播放 | ✅ | mpv HWND 内嵌播放、DASH 音视频、弹幕、字幕、倍速、音量、截图、画中画 |
| 点赞/投币/收藏 | ✅ | 已登录可用 |
| 评论 | ✅ 列表 | 评论区展示（UP 昵称点击跳转待补） |
| UP 主空间 | ✅ | `/space/:mid`：Banner/头像/认证/统计 + 投稿网格（分页）+ 动态列表 |
| 我的 | ✅ | 本地播放历史（近 2 天、分页）、稍后再看、离线缓存 |
| 稍后再看 | ✅ | 本地持久化（不依赖 B 站账号接口），视频页一键加入/移除 |
| 离线缓存 | ✅ 下载 | Rust 下载引擎：DASH video.m4s + audio.m4s 并发下载，进度事件实时推送，索引持久化，MineView 可视化管理。**离线本地播放尚未接入** |
| 番剧 | ❌ 已移除 | `/x/pgc/season/web/recommend` 被风控返回 HTML；代码已全部删除，需要时从 git 历史找回 |
| 收藏夹 | 🚧 占位 | 需要 B 站收藏夹 folder_id 接口 |
| 直播 | 🚧 未做 | 侧边栏入口 disabled |

---

## 技术栈

**前端**

- Vue 3 `<script setup>` + TypeScript
- Vite 6
- Vue Router 4（hash 模式由 Tauri 承载）
- Pinia（`src/stores/`，目前主要是 auth/settings）
- Tailwind CSS（自定义 `bili-pink #FB7299`、`bili-card`、`rounded-bili`、`shadow-card(-hover)` 等 token，见 `tailwind.config.js`）

**桌面/后端**

- Tauri 2（identifier：`com.bilimvp.client`）
- Rust（edition 见 `src-tauri/Cargo.toml`）
- reqwest 0.12（rustls-tls，统一走 `BiliClient`，自动带 Cookie + UA + Referer + WBI 签名）
- tokio（下载并发、进程、异步命令）
- libmpv 2（`libmpv-2.dll` 通过 **Git LFS** 入库，位于 `src-tauri/resources/mpv/`）
- Windows HWND 嵌入（`windows`/`winapi` 风格的 FFI，见 `mpv_embed/`）

---

## 目录结构

```
bilibili/
├─ index.html
├─ package.json                 # npm scripts: dev / build / tauri / typecheck
├─ vite.config.ts
├─ tailwind.config.js
├─ 启动最新版.cmd               # Windows 下直接启动 release exe 的快捷脚本
│
├─ src/                         # ===== 前端 =====
│  ├─ main.ts
│  ├─ App.vue                   # <router-view> + keep-alive include=['HomeView','FeedsView','MineView']
│  ├─ api/index.ts              # 所有 invoke() 封装（前端调 Rust 的唯一入口）
│  ├─ types/index.ts            # 与 Rust serde 结构对应的 TS 类型（snake_case 原样）
│  ├─ router/index.ts           # 路由表（见下文）
│  ├─ stores/
│  │  ├─ auth.ts                # 登录用户状态
│  │  └─ settings.ts            # 应用设置
│  ├─ components/
│  │  ├─ BiliImg.vue            # ★关键：所有 B 站图片必须用它（Rust proxy_image 带 Referer 代拉）
│  │  ├─ VideoCard.vue          # 视频卡片，grid/row 两种形态；UP 名可点 → /space/:mid
│  │  ├─ layout/
│  │  │  ├─ AppHeader.vue       # 顶栏（搜索框等）
│  │  │  └─ AppSidebar.vue      # 侧边导航
│  │  └─ player/
│  │     └─ MpvPlayer.vue       # ★核心播放器组件：embed rect / 控制条 / 弹幕 / PiP / 进度上报
│  └─ views/
│     ├─ HomeView.vue           # 首页：继续观看 + 推荐网格
│     ├─ FeedsView.vue          # 精选：全屏纵向滑动 + 自动播放（keep-alive）
│     ├─ SearchView.vue         # 搜索结果
│     ├─ VideoView.vue          # 视频详情：播放器 + 简介 + 评论 + 点赞/投币/收藏/稍后再看/下载
│     ├─ UpSpaceView.vue        # UP 主空间：投稿 / 动态 tab
│     ├─ MineView.vue           # 我的：历史 / 稍后再看 / 离线缓存 / 收藏(占位)
│     ├─ LoginView.vue          # 扫码登录
│     └─ SettingsView.vue       # 设置（补帧依赖下载、播放器/画质增强等）
│
└─ src-tauri/                   # ===== Rust 后端 =====
   ├─ Cargo.toml
   ├─ tauri.conf.json           # resources: ["resources/**/*"]
   ├─ build.rs
   ├─ capabilities/default.json
   ├─ icons/
   ├─ resources/
   │  ├─ mpv/                   # ★Git LFS：libmpv-2.dll(121M)、mpv.exe(119M)、input.conf
   │  └─ vs/                    # VapourSynth 补帧脚本 rife.vpy / svp.vpy（运行时需另装 VS）
   ├─ examples/                  # 独立调试小工具：mpv_check / danmaku_check / live_check
   └─ src/
      ├─ main.rs                # 仅调用 lib 的 run()
      ├─ lib.rs                 # ★Tauri Builder、全部 #[tauri::command]、invoke_handler、资源路径解析
      ├─ error.rs               # AppError / AppResult（统一错误序列化给前端）
      ├─ settings.rs            # data.json：凭据 Cookie、设置、WatchProgress、WatchLaterItem + CRUD
      ├─ download.rs            # 离线下载引擎 + download_index.json + download://progress 事件
      ├─ mpv/mod.rs             # mpv 高层封装（load/play/pause/seek/volume/speed/截图…）
      ├─ mpv_embed/mod.rs       # ★Windows HWND 嵌入、子类化 WndProc、embed rect、窗口模式
      └─ bili/
         ├─ mod.rs
         ├─ client.rs           # ★BiliClient：reqwest + Cookie 存储 + UA/Referer + WBI 签名 GET
         ├─ auth.rs             # 扫码登录：申请二维码 / 轮询
         ├─ content.rs          # 首页推荐、搜索、视频详情、评论
         ├─ player.rs           # playurl（DASH）、弹幕 XML、字幕
         ├─ interact.rs         # 点赞 / 投币 / 收藏 / 历史上报
         ├─ space.rs            # UP 空间信息 / 投稿列表 / 动态
         └─ models.rs           # 各 API 的 serde 结构
```

---

## 环境准备

1. **Node.js ≥ 18** 与 npm
2. **Rust stable（MSVC 工具链）**：<https://www.rust-lang.org/tools/install>（Windows 需 Visual Studio C++ Build Tools）
3. **WebView2 Runtime**：Win11 自带；Win10 一般也有，没有则安装 Evergreen Bootstrapper
4. **Git LFS**（克隆本仓库前必须安装）：<https://git-lfs.com/>
   ```bash
   git lfs install
   ```
5. **mpv 运行时**：已通过 Git LFS 放在 `src-tauri/resources/mpv/`，正常 `git clone` + LFS 拉取即可获得 `libmpv-2.dll` 与 `mpv.exe`。
   - 如果 LFS 对象没拉下来（文件是 130 字节左右的 pointer 文本，典型于未安装 git-lfs 的 Agent/CI 环境），**一键修复**：
     ```powershell
     powershell -ExecutionPolicy Bypass -File scripts\setup-mpv.ps1
     ```
     脚本会先尝试 `git lfs pull`，失败则从 GitHub Release `v0.1.0` 下载 `libmpv-2.dll` / `mpv.exe`（约 240MB，与 LFS 对象一致）到 `src-tauri/resources/mpv/`。
   - 也可手动下载：<https://github.com/chairnonbog-spec/bilibili-mpv-client/releases/tag/v0.1.0>（Assets 里的 `libmpv-2.dll`、`mpv.exe`）。
   - ⚠️ 不要使用网上来历不明的 `libmpv.zip`：曾出现过 26MB 的截断坏包（无 ZIP 中央目录，解压必失败）。以 Release 资产或 LFS 对象（`libmpv-2.dll` 126,313,984 字节、`mpv.exe` 约 119MB）为准。
6. （可选）**VapourSynth + RIFE/SVP**：补帧功能需要，脚本在 `src-tauri/resources/vs/`，依赖可在「设置」页点下载，或参考 `lib.rs` 中 `check_interp_deps` / `open_interp_download` 的路径逻辑手动放置。

---

## 快速开始

```bash
# 1. 克隆（LFS 文件会自动下载，约 240MB）
git clone https://github.com/chairnonbog-spec/bilibili-mpv-client.git
cd bilibili-mpv-client
git lfs pull          # 确认大文件真实存在（非 pointer 文本）

# 2. 安装前端依赖
npm install

# 3. 开发模式（会同时启动 vite dev server 与 cargo debug 编译）
npm run tauri dev
```

- 首次 `cargo` 编译需要几分钟（下载并编译 Tauri/reqwest/tokio 等依赖），后续增量编译很快。
- 只做前端类型检查：`npm run typecheck`
- 只检查 Rust：`cd src-tauri && cargo check`
- 调试用的独立 Rust 示例：`cargo run --example mpv_check`（`examples/` 下还有弹幕/直播检查工具）

---

## 构建与发布

```bash
npm run tauri build
```

产物：

- 免安装可执行：`src-tauri/target/release/bilibili-mpv-client.exe`
- NSIS 安装包：`src-tauri/target/release/bundle/nsis/bilibili-mpv-client_0.1.0_x64-setup.exe`（约 72MB，mpv 与资源会被 Tauri 打进安装包）

版本号在 `src-tauri/tauri.conf.json` 的 `version` 与 `src-tauri/Cargo.toml` 的 `version`，发版时两处一起改。

> 构建后 `src-tauri/target/` 体积可达 10GB+，清理时保留 `target/release/bundle/` 下的安装包后整个 `target/` 可直接删除，不影响源码。

---

## 运行时数据位置

Tauri identifier 为 `com.bilimvp.client`，Windows 上应用数据目录通常是：

```
C:\Users\<用户名>\AppData\Roaming\com.bilimvp.client\
├─ data.json                  # 登录 Cookie、设置、播放历史(WatchProgress)、稍后再看(WatchLaterItem)
├─ download_index.json        # 离线下载任务索引（状态/路径/大小）
└─ downloads\
   └─ {bvid}_{cid}\
      ├─ video.m4s            # DASH 视频流
      └─ audio.m4s            # DASH 音频流
```

- 代码入口：`settings.rs` 的 `Store::load(app_data_dir)`、`download.rs` 的 `DownloadManager::new(app_data_dir)`
- 开发时若想「清空登录/重置状态」，删除 `data.json` 即可。
- mpv 资源路径解析：`lib.rs::resources_root()` 兼容 `resource_dir()/resources`（打包后）与开发目录；找不到时回退到 `src-tauri/resources/mpv`（见 `lib.rs` 约 695–750 行）。

---

## 核心架构（继续开发必读）

### 1. mpv HWND 内嵌（最容易踩坑的部分）

Windows 上 mpv 以子窗口方式盖在 WebView2 之上，HWND 层级：

```
mpv D3D11 render HWND   ← 最高，会盖住一切 DOM（所以控制条必须给它留出区域）
mpv host HWND
WebView2（整个 Vue 页面，含 DOM 覆盖层）
```

关键命令链（前端 `MpvPlayer.vue` → Rust `mpv_embed/mod.rs`）：

- `player_set_window_mode("playing")`：从 PiP/游离态回到内嵌 → Rust `exit_to_inline()` → `attach_child()` + `SetWindowPos(SW_SHOW)`
- `player_set_embed_rect(x, y, w, h)`：Rust `set_child_rect()` 精确移动/缩放 mpv host 窗口（坐标是 WebView2 客户区 CSS 像素 × DPR）
- `player_toggle_pip`：画中画（mpv 自己的窗口，DOM 控制条不可用）

**已修复的致命坑（不要回退）**：`hide_child()` 里**不能**把 `mpv_hwnd` 置 0。早期版本置 0 后，再次 `attach_child()` 读到 render HWND = 0，render 窗口永远不会 `SW_SHOW`，表现为返回页面后视频区域全黑。现在 `hide_child` 只还原 WndProc、保留 hwnd；`attach_input_wndproc` 通过检查 `GWL_WNDPROC` 是否已经是自己的 proc 来决定是否重新子类化（而不是用 `mpv_hwnd != 0` 判断）。

布局约束：内嵌区域必须由 DOM 明确给出（`MpvPlayer` 用 ResizeObserver 量容器 → `applyEmbedRect`）。FeedsView 的卡片用 `h-full` + flex 链闭合（不能用 `h-screen`，因为可用高度是视口减去 Header/Sidebar）。

### 2. 前端播放器与页面生命周期

- `MpvPlayer.vue` props 包含 `videoAid` / `videoMid`（用于播放进度上报关联）、`disableAutoPip`（FeedsView 传 `true`，防止 keep-alive 停用后 ResizeObserver 检测越界自动弹 PiP；只有 VideoView 详情页允许自动 PiP）。
- 对外暴露 `reload()`：FeedsView 在 `onActivated` 时调用——先 `setWindowMode("playing")`（触发 Rust 重新 attach+show），再 `applyEmbedRect()`，再 `loadCurrent()`。
- FeedsView 滚动位置恢复：`onActivated` 中 `scrollTop = currentIdx * container.clientHeight` 瞬间跳转（不要用 smooth `scrollIntoView`，会有动画闪烁）。
- `App.vue` 的 `<keep-alive :include="['HomeView','FeedsView','MineView']">` 按组件 `defineOptions({ name })` 匹配；新增需要缓存的页面时，**两处名字必须一致**。

### 3. B 站 API 层与 WBI 签名

- 所有请求走 `bili/client.rs::BiliClient::get(url, params, wbi)`：
  - 自动附加 `User-Agent`、`Referer: https://www.bilibili.com/`、登录后的 `Cookie` 罐；
  - `wbi=true` 时自动取 `img_key/sub_key`（nav 接口）做 WBI 签名（`w_rid` + `wts`）；
  - 返回 `serde_json::Value`，各模块自行取字段（B 站接口字段经常变，且 `data` 层级因接口而异）。
- **空间信息接口的坑**：`/x/space/wbi/acc/info` 的 `face/name/mid/sign` 直接在 `data` 根层，**没有** `data.card` 嵌套；获赞字段是 `stat.like`（单数），该接口不返回投稿数。
- **风控坑**：部分接口（如 `/x/pgc/season/web/recommend`）会直接返回 HTML 错误页（HTTP 200 但不是 JSON），表现为 reqwest `error decoding response body`。遇到这类接口先 `curl` 验证返回体，换用稳定的官方接口或带 Cookie 的登录态接口。
- 已封装接口见 `bili/` 各文件；前端只通过 `src/api/index.ts` 的 `api.*` 调用，不要在组件里直接 `fetch`/`invoke` 裸字符串（便于统一改命令名）。

### 4. 图片防盗链：必须用 `<BiliImg>`

B 站 CDN（`i0.hdslb.com` 等）对没有 `Referer: https://www.bilibili.com/` 的图片请求返回 403。由于 WebView2 里无法给 `<img>` 统一加 Referer，方案是：

- 前端统一使用 `src/components/BiliImg.vue`（props：`src / alt / imgClass`）；
- 组件调用 Rust 命令 `proxy_image(url)`，由 `BiliClient` 带 Referer 拉取后转成 data URI（或缓存）返回；
- **新增任何 B 站图片（封面、头像、Banner、动态图）都必须用 `<BiliImg>`，不要写原生 `<img :src="biliUrl">`**。

### 5. 登录与凭据

- `LoginView.vue` → `get_login_qrcode` 拿到二维码 URL（前端渲染）→ `poll_login_qrcode` 轮询；
- 登录成功后 Cookie（含 `SESSDATA` 等）保存在 `data.json`，之后 `BiliClient` 启动时加载；
- 命令：`get_login_user` / `logout`。**不要把真实 Cookie 提交到仓库**（data.json 在 AppData，不在项目内）。

### 6. 播放进度 / 稍后再看 / 下载

- `WatchProgress`（`settings.rs`）：字段含 `bvid/cid/title/pic/owner/duration/position/updatedAt/aid/mid`，`save_watch_progress` 为 upsert；`list_progress` 最多返回 50 条，前端 MineView 再按「近 2 天」过滤分页。
- `WatchLaterItem`：本地稍后再看，键为 `bvid+cid`，命令 `add/remove/list/is_in_watch_later`。
- `download.rs`：
  - `start_download` 接收前端从 `get_play_info` 得到的 DASH `videoUrl/audioUrl`（以及标题/封面/UP 等元数据），`tokio::join!` 并发下载两条流到 `downloads/{bvid}_{cid}/`；
  - 通过 `app.emit("download://progress", DownloadProgress{...})` 推送状态（`waiting/downloading/done/error`、已下载字节、总字节）；
  - 索引持久化在 `download_index.json`；`remove_download` 同时删目录与索引。
  - MineView `onMounted` 里 `listen<DownloadProgress>("download://progress", ...)` 实时更新卡片进度，`onBeforeUnmount` 统一 unlisten。

### 7. 前端类型与 Rust 结构对应

`src/types/index.ts` 直接使用 Rust serde 序列化后的 **snake_case** 字段名（如 `season_id` 已随番剧删除；现存如 `video_downloaded`、`updated_at` 等）。改 Rust struct 时同步改 TS interface 与 `api/index.ts` 的 invoke 参数名（Tauri 命令参数默认 snake_case 对应 JS  camelCase 由 Tauri 自动转换：Rust `video_aid: Option<i64>` ↔ JS `videoAid`）。

---

## Tauri Commands 清单

在 `src-tauri/src/lib.rs` 的 `tauri::generate_handler!` 注册，前端统一从 `src/api/index.ts` 调用：

**认证/用户**
`get_login_user` · `get_login_qrcode` · `poll_login_qrcode` · `logout`

**内容/浏览**
`get_recommend` · `search_videos` · `get_video_detail` · `get_comments`
`get_space_info` · `get_space_videos` · `get_space_dynamics`
`proxy_image`

**互动**
`video_like` · `video_coin` · `video_favorite` · `report_history`

**播放/弹幕/字幕**
`get_play_info` · `get_danmaku_ass` · `get_subtitles`
`player_load` · `player_play` · `player_pause` · `player_seek`
`player_set_volume` · `player_set_speed` · `player_set_fullscreen`
`player_toggle_danmaku` · `player_reload_danmaku`
`player_load_subtitle` · `player_load_subtitle_track` · `player_set_sub_visible`
`player_set_interp` · `player_set_quality_enhancer`
`player_set_embed_rect` · `player_set_window_mode` · `player_set_window_rect`
`player_set_topmost` · `player_prewarm` · `player_screenshot` · `player_toggle_pip`

**本地数据**
`get_watch_progress` · `save_watch_progress` · `list_watch_progress` · `remove_watch_progress`
`add_watch_later` · `remove_watch_later` · `list_watch_later` · `is_in_watch_later`

**下载**
`start_download` · `list_downloads` · `remove_download` · `is_downloaded`

**设置/补帧**
`get_settings` · `save_settings` · `check_interp_deps` · `open_interp_download`

---

## 前端路由

| path | name | 组件 | keep-alive |
|---|---|---|---|
| `/` → `/home` | — | 重定向 | |
| `/home` | `home` | HomeView | ✅ |
| `/feeds` | `feeds` | FeedsView | ✅ |
| `/search` | `search` | SearchView | |
| `/video/:bvid` | `video` | VideoView（query: `cid`） | |
| `/space/:mid` | `space` | UpSpaceView（watch `$route.params.mid` 重新加载） | |
| `/mine` | `mine` | MineView | ✅ |
| `/login` | `login` | LoginView | |
| `/settings` | `settings` | SettingsView | |

跳转约定：视频卡片 → `{ name: 'video', params: { bvid }, query: { cid } }`；UP 名/头像 → `/space/:mid`。

---

## 已知问题与 TODO

**P0/P1（功能补全）**

- [ ] **离线缓存本地播放**：文件已下载为 `video.m4s` + `audio.m4s`（分离的 DASH 流）。需要：
  - 方案 A：调 mpv 同时加载两个文件（`video-file` + `audio-file` 或外部音轨），新增 `player_load_local(downloadId)` 命令；
  - 方案 B：下载完成后用 ffmpeg 合并为单个 mp4（需引入 ffmpeg 二进制/LFS）。
  - MineView 缓存卡片当前点击是跳回在线视频页，需要改为本地播放入口并显示「离线」标识。
- [ ] **收藏夹**：MineView 的「我的收藏」仍是占位；接入 B 站收藏夹列表 `/x/v3/fav/folder/created/list-all` 与内容 `/x/v3/fav/resource/list`（需登录 + WBI/风控）。
- [ ] **VideoView 评论区**：评论用户头像/昵称改为 `<BiliImg>` + 可点击跳 `/space/:mid`（当前为纯文本）。
- [ ] **UpSpaceView Banner**：`acc/info` 不返回 banner，需要从空间页面或其他接口补（当前可能为空，显示渐变兜底）。

**P2（体验/工程）**

- [ ] 直播板块（侧边栏入口当前 disabled）
- [ ] 搜索分页、搜索建议
- [ ] 历史记录删除单条/清空（命令已有 `remove_watch_progress`，UI 待补）
- [ ] 下载任务的暂停/继续/重试（当前失败可删后重建）
- [ ] 番剧：如要恢复，注意必须换未被风控的接口（见上文风控坑），git 历史中有完整实现（`bangumi.rs` + `AnimeView.vue`，commit 早于「移除番剧」）
- [ ] 自动更新（Tauri updater + GitHub Releases）
- [ ] README 英文版 / 截图
- [ ] CI：GitHub Actions 跑 `npm run typecheck` + `cargo check`，tag 时自动出 NSIS 安装包到 Release

**代码卫生**

- ~~`mpv_embed/mod.rs` 的 `unused_mut` warning~~ 已修复（2026-12-17）。

**已加固（2026-12-17，来自外部代码审计）**

- [x] `data.json` / `download_index.json` 改为「临时文件 + rename」原子写入；JSON 解析失败时坏文件备份为 `*.corrupt-<unix_ts>` 而不是静默清空（`src-tauri/src/store_util.rs`）。
- [x] UP 空间信息 / 动态的 serde 结构统一 `rename_all = "camelCase"`，修复粉丝数、关注数、视频数、认证、动态 id/时间在前端恒为空的字段错位。
- [x] 离线下载改为 `resp.chunk()` 分块流式写盘（不再整条 `bytes()` 进内存），并按 ~200ms 节流更新已下载字节 + 推送 `download://progress`，修复进度条恒 0。
- [x] WBI 密钥遇到 `-352/-412` 时自动失效重取并重试一次（GET 与 POST 签名请求均覆盖）。
- [x] 无 Git LFS 环境可用 `scripts/setup-mpv.ps1` 从 Release 拉取 mpv 运行时。

---

## 常见坑与排查

| 现象 | 原因 / 处理 |
|---|---|
| 所有封面/头像 403 或不显示 | 是否误用了原生 `<img>`？换成 `<BiliImg>`；并确认 Rust `proxy_image` 命令已注册 |
| 返回精选/首页后视频区域黑屏 | `hide_child` 是否又把 `mpv_hwnd` 置 0 了？恢复「保留 hwnd、只还原 WndProc」的实现 |
| 精选页控制条看不见 / HWND 挤出布局 | mpv HWND 区域由 `applyEmbedRect` 决定；检查卡片高度链是否 `h-full` + flex `min-h-0`，不要用 `h-screen` |
| 离开精选页自动弹画中画 | `MpvPlayer` 是否传了 `disable-auto-pip`（FeedsView 必须传） |
| Rust 报 `error decoding response body` | B 站接口返回了 HTML 风控页；用 curl 带 UA/Referer/Cookie 验证，换接口或补登录态/WBI |
| 空间页所有字段为空 | 检查是否错误地从 `data.card` 取值；`acc/info` 的字段在 `data` 根层 |
| `git clone` 后 DLL 只有 100 多字节 | 没装/没启用 Git LFS，执行 `git lfs install && git lfs pull` |
| `npm run tauri dev` 链接失败找不到 mpv | 确认 `src-tauri/resources/mpv/libmpv-2.dll` 是真实 121MB 文件而非 LFS pointer；`cargo clean` 后重新编译 |
| 端口/进程占用导致 exe 无法删除 | 正在运行的 `bilibili-mpv-client.exe`（含 dev 嵌入的实例）会锁住 `target/debug`，先停 dev / 结束进程再清理 |
| 登录态丢失 | 删除了 AppData 下 `data.json`；或 Cookie 过期，重新扫码 |

---

## Git LFS 说明

以下大文件通过 **Git LFS** 管理（规则写在 `.gitattributes`）：

```
src-tauri/resources/mpv/*.dll filter=lfs ...
src-tauri/resources/mpv/*.exe filter=lfs ...
```

- 普通 `git clone` / `git pull` 若已安装 LFS 会自动拉取；
- 在新机器/新 Agent 环境继续开发时，**务必先 `git lfs pull` 再 `npm run tauri dev`**；
- GitHub LFS 免费额度为 1GB 存储 / 每月 1GB 下载流量，本仓库 LFS 对象约 240MB；若额度用尽，可改为从 GitHub Release 下载 mpv 运行时并放到 `src-tauri/resources/mpv/`（文件名保持 `libmpv-2.dll`、`mpv.exe`）。

---

## 给下一个 Agent 的快速交接

1. 先跑通：`git lfs pull` → `npm install` → `npm run tauri dev`，确认首页推荐能加载、点进视频有画面有声音。
2. 改动顺序建议：先读 `src/api/index.ts`（前端能力边界）→ `src-tauri/src/lib.rs`（全部命令与注册）→ `src-tauri/src/bili/client.rs`（网络层）→ `src/components/player/MpvPlayer.vue` + `src-tauri/src/mpv_embed/mod.rs`（播放/窗口）。
3. 任何新页面：建 `src/views/XxxView.vue`（如需 keep-alive 记得 `defineOptions({ name: 'XxxView' })` 并加入 `App.vue` include）→ 注册路由 → 侧边栏/入口 → 需要新后端能力时在 `bili/` 加函数、`lib.rs` 加 command 并注册、`api/index.ts` 加封装、`types/index.ts` 加类型。
4. 提交前：`npm run typecheck` + `cd src-tauri && cargo check` 必须通过；不要提交 `target/`、`node_modules/`、安装包与任何真实 Cookie/`data.json`。
