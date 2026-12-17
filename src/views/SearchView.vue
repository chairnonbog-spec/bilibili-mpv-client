<script setup lang="ts">
import { ref, watch } from "vue";
import { useRoute } from "vue-router";
import { api } from "@/api";
import type { VideoCard } from "@/types";
import VideoCardItem from "@/components/VideoCard.vue";

const route = useRoute();
const videos = ref<VideoCard[]>([]);
const loading = ref(false);
const error = ref("");
const currentKeyword = ref("");

async function doSearch(keyword: string) {
  if (!keyword) return;
  loading.value = true;
  error.value = "";
  currentKeyword.value = keyword;
  try {
    videos.value = await api.searchVideos(keyword, 1);
  } catch (e) {
    error.value = "搜索失败：" + (e as Error).message;
  } finally {
    loading.value = false;
  }
}

watch(
  () => route.query.keyword,
  (kw) => {
    if (typeof kw === "string") doSearch(kw);
  },
  { immediate: true }
);
</script>

<template>
  <div class="h-full overflow-y-auto px-6 py-5">
    <h2 class="mb-4 text-xl font-bold text-bili-text">
      搜索结果<span v-if="currentKeyword" class="ml-2 text-base font-normal text-bili-faint"
        >“{{ currentKeyword }}”</span
      >
    </h2>
    <div v-if="loading" class="py-20 text-center text-bili-faint">搜索中...</div>
    <div v-else-if="error" class="py-20 text-center text-bili-pink">{{ error }}</div>
    <template v-else>
      <div
        class="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
      >
        <VideoCardItem v-for="v in videos" :key="v.bvid" :video="v" />
      </div>
      <div
        v-if="videos.length === 0"
        class="py-20 text-center text-bili-faint"
      >
        未找到相关视频
      </div>
    </template>
  </div>
</template>
