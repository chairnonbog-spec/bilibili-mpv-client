<script setup lang="ts">
import { useRoute } from "vue-router";
import { computed } from "vue";

const route = useRoute();
const activeName = computed(() => route.name as string);

const navItems = [
  { name: "home", label: "首页", icon: "🏠" },
  { name: "feeds", label: "精选", icon: "🎬" },
  { name: "mine", label: "我的", icon: "👤" },
  { name: "search", label: "搜索", icon: "🔍" },
  { name: "live", label: "直播", icon: "🔴", disabled: true },
  { name: "dynamic", label: "动态", icon: "✨", disabled: true },
  { name: "settings", label: "设置", icon: "⚙️" },
];
</script>

<template>
  <aside class="flex w-[180px] shrink-0 flex-col bg-white py-3 shadow-sm">
    <div class="mb-4 flex items-center gap-2 px-5">
      <span class="text-2xl">📺</span>
      <span class="text-lg font-bold text-bili-pink">bilibili</span>
    </div>
    <nav class="flex flex-col gap-1 px-3">
      <router-link
        v-for="item in navItems"
        :key="item.name"
        :to="item.disabled ? '#' : { name: item.name }"
        :class="[
          'flex items-center gap-3 rounded-bili px-3 py-2.5 text-sm transition-colors',
          activeName === item.name
            ? 'bg-bili-pink-light font-medium text-bili-pink'
            : 'text-bili-subtext hover:bg-gray-100',
          item.disabled ? 'cursor-not-allowed opacity-40' : '',
        ]"
        @click.prevent="item.disabled ? null : undefined"
      >
        <span class="text-base">{{ item.icon }}</span>
        <span class="flex items-center gap-1.5">
          {{ item.label }}
        </span>
        <span
          v-if="item.disabled"
          class="ml-auto rounded bg-gray-100 px-1 text-[10px] text-bili-faint"
          >敬请期待</span
        >
      </router-link>
    </nav>
  </aside>
</template>
