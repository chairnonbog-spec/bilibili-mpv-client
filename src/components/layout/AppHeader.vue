<script setup lang="ts">
import { ref, computed } from "vue";
import { useRouter, useRoute } from "vue-router";
import { invoke } from "@tauri-apps/api/core";
import { useAuthStore } from "@/stores/auth";
import BiliImg from "@/components/BiliImg.vue";

const router = useRouter();
const route = useRoute();
const auth = useAuthStore();
const keyword = ref("");
const menuOpen = ref(false);

const canGoBack = computed(() => {
  const n = route.name as string;
  return n && n !== "home" && n !== "login" && n !== "search";
});

function onSearch() {
  const kw = keyword.value.trim();
  if (!kw) return;
  router.push({ name: "search", query: { keyword: kw } });
}

function goLogin() {
  router.push({ name: "login" });
}

function goBack() {
  router.back();
}

async function doLogout() {
  try {
    await invoke<void>("logout");
    await auth.refresh();
    menuOpen.value = false;
    router.push({ name: "home" });
  } catch (e) {
    alert((e as Error).message);
  }
}

function toggleMenu() {
  menuOpen.value = !menuOpen.value;
}
</script>

<template>
  <header
    class="flex h-14 shrink-0 items-center gap-3 border-b border-bili-line bg-white px-4"
  >
    <button
      v-if="canGoBack"
      class="flex h-9 w-9 items-center justify-center rounded-full text-lg text-bili-subtext hover:bg-bili-bg hover:text-bili-pink"
      title="返回"
      @click="goBack"
    >
      ←
    </button>
    <div v-else class="h-9 w-9" />

    <div class="flex flex-1 items-center">
      <div class="flex w-[420px] max-w-full items-center">
        <input
          v-model="keyword"
          type="text"
          placeholder="搜索视频、UP主"
          class="h-9 flex-1 rounded-l-full border border-bili-line border-r-0 bg-bili-bg px-4 text-sm outline-none focus:border-bili-pink"
          @keyup.enter="onSearch"
        />
        <button
          class="flex h-9 items-center rounded-r-full border border-bili-line bg-bili-bg px-4 text-sm text-bili-subtext hover:border-bili-pink hover:text-bili-pink"
          @click="onSearch"
        >
          🔍
        </button>
      </div>
    </div>

    <div class="flex items-center gap-3">
      <template v-if="auth.user?.isLogin">
        <div class="relative">
          <button
            class="flex items-center gap-2 rounded-full px-2 py-1 hover:bg-bili-bg"
            @click="toggleMenu"
          >
            <BiliImg
              :src="auth.user.face"
              :alt="auth.user.uname"
              img-class="h-9 w-9 rounded-full object-cover"
            />
            <span class="text-sm text-bili-text">{{ auth.user.uname }}</span>
            <span class="text-xs text-bili-faint">▾</span>
          </button>
          <div
            v-if="menuOpen"
            class="absolute right-0 top-full z-50 mt-1 w-36 rounded-md border border-bili-line bg-white shadow-lg"
          >
            <button
              class="block w-full rounded-bili px-3 py-2 text-left text-sm hover:bg-bili-bg"
              @click="doLogout"
            >
              退出登录
            </button>
          </div>
        </div>
      </template>
      <button v-else class="bili-btn-primary" @click="goLogin">登录</button>
    </div>
  </header>
</template>
