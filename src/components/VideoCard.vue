<script setup lang="ts">
import { useRouter } from "vue-router";
import type { VideoCard } from "@/types";
import BiliImg from "./BiliImg.vue";

defineProps<{
  video: VideoCard;
  /** 卡片样式：grid=纵向（首页），row=横向左封面右标题（相关推荐） */
  variant?: "grid" | "row";
}>();
const router = useRouter();

function open(bvid: string) {
  router.push({ name: "video", params: { bvid } });
}
function openOwner(e: Event, mid: number) {
  e.stopPropagation();
  if (mid && mid > 0) router.push({ name: "space", params: { mid } });
}
</script>

<template>
  <!-- ===== 纵向 grid（首页/搜索页） ===== -->
  <div
    v-if="variant !== 'row'"
    class="group cursor-pointer overflow-hidden rounded-bili bg-bili-card shadow-card transition-all hover:shadow-card-hover"
    @click="open(video.bvid)"
  >
    <div class="relative aspect-video overflow-hidden bg-gray-200">
      <BiliImg
        :src="video.pic"
        :alt="video.title"
        img-class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
      />
      <span
        class="absolute bottom-1 right-1 rounded bg-black/60 px-1.5 py-0.5 text-[11px] text-white"
        >{{ video.duration }}</span
      >
      <span
        v-if="video.reason"
        class="absolute left-1 top-1 rounded bg-bili-pink/90 px-1.5 py-0.5 text-[11px] text-white"
        >{{ video.reason }}</span
      >
    </div>
    <div class="p-2.5">
      <h3
        class="line-clamp-2 min-h-[2.5rem] text-sm font-medium leading-5 text-bili-text group-hover:text-bili-pink"
      >
        {{ video.title }}
      </h3>
      <div class="mt-2 flex items-center justify-between text-xs text-bili-faint">
        <span
          class="truncate cursor-pointer hover:text-bili-pink hover:underline"
          @click="openOwner($event, video.mid)"
        >UP: {{ video.owner }}</span>
      </div>
      <div class="mt-1 flex items-center gap-3 text-xs text-bili-faint">
        <span>▶ {{ video.play }}</span>
        <span>💬 {{ video.danmaku }}</span>
      </div>
    </div>
  </div>

  <!-- ===== 横向 row（相关推荐） ===== -->
  <div
    v-else
    class="group flex cursor-pointer gap-2 rounded-lg bg-bili-card p-2 transition-colors hover:bg-[#F4F4F5]"
    @click="open(video.bvid)"
  >
    <!-- 左：封面 -->
    <div class="relative h-[72px] w-[120px] flex-shrink-0 overflow-hidden rounded-md bg-gray-200">
      <BiliImg
        :src="video.pic"
        :alt="video.title"
        img-class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
      />
      <span
        class="absolute bottom-1 right-1 rounded bg-black/60 px-1 py-0.5 text-[10px] text-white"
        >{{ video.duration }}</span
      >
    </div>
    <!-- 右：标题 + UP + 数据 -->
    <div class="flex min-w-0 flex-1 flex-col">
      <h4
        class="line-clamp-2 text-[13px] font-medium leading-[18px] text-bili-text group-hover:text-bili-pink"
      >
        {{ video.title }}
      </h4>
      <span
        v-if="video.reason"
        class="mt-1 inline-flex w-fit rounded bg-bili-pink/90 px-1.5 py-0.5 text-[10px] text-white"
        >{{ video.reason }}</span
      >
      <div class="mt-auto flex items-center gap-2 text-[11px] text-bili-faint">
        <span
          class="truncate cursor-pointer hover:text-bili-pink hover:underline"
          @click="openOwner($event, video.mid)"
        >{{ video.owner }}</span>
      </div>
      <div class="mt-0.5 flex items-center gap-2 text-[11px] text-bili-faint">
        <span>{{ video.play }} 播放</span>
        <span>{{ video.danmaku }} 弹幕</span>
      </div>
    </div>
  </div>
</template>
