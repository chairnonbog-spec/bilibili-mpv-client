import { defineStore } from "pinia";
import { ref } from "vue";
import { api } from "@/api";
import type { UserInfo } from "@/types";

export const useAuthStore = defineStore("auth", () => {
  const user = ref<UserInfo | null>(null);
  const loading = ref(false);

  async function refresh() {
    try {
      user.value = await api.getLoginUser();
    } catch (e) {
      console.error("刷新登录态失败", e);
      user.value = null;
    }
  }

  async function logout() {
    await api.logout();
    user.value = null;
  }

  return { user, loading, refresh, logout };
});
