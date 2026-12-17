<script setup lang="ts">
import { onMounted } from "vue";
import AppSidebar from "@/components/layout/AppSidebar.vue";
import AppHeader from "@/components/layout/AppHeader.vue";
import { useAuthStore } from "@/stores/auth";
import { useSettingsStore } from "@/stores/settings";
import { playerApi } from "@/api";

const auth = useAuthStore();
const settings = useSettingsStore();

onMounted(async () => {
  await settings.load();
  await auth.refresh();
  // 后台预热 mpv，不阻塞 UI
  playerApi.prewarm().catch(() => {});
});
</script>

<template>
  <!-- 根容器不透明：视频由独立 child HWND 盖在播放器区域，其余 UI 正常显示 -->
  <div class="flex h-full w-full overflow-hidden bg-white">
    <AppSidebar />
    <div class="flex min-w-0 flex-1 flex-col">
      <AppHeader />
      <main class="min-h-0 flex-1 overflow-y-auto">
        <router-view v-slot="{ Component }">
          <keep-alive :include="['HomeView', 'FeedsView', 'MineView']">
            <component :is="Component" />
          </keep-alive>
        </router-view>
      </main>
    </div>
  </div>
</template>
