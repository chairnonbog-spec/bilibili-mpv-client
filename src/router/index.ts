import { createRouter, createWebHistory } from "vue-router";

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: "/", redirect: "/home" },
    {
      path: "/home",
      name: "home",
      component: () => import("@/views/HomeView.vue"),
    },
    {
      path: "/search",
      name: "search",
      component: () => import("@/views/SearchView.vue"),
    },
    {
      path: "/feeds",
      name: "feeds",
      component: () => import("@/views/FeedsView.vue"),
    },
    {
      path: "/mine",
      name: "mine",
      component: () => import("@/views/MineView.vue"),
    },
    {
      path: "/space/:mid",
      name: "space",
      component: () => import("@/views/UpSpaceView.vue"),
    },
    {
      path: "/video/:bvid",
      name: "video",
      component: () => import("@/views/VideoView.vue"),
    },
    {
      path: "/login",
      name: "login",
      component: () => import("@/views/LoginView.vue"),
    },
    {
      path: "/settings",
      name: "settings",
      component: () => import("@/views/SettingsView.vue"),
    },
  ],
});

export default router;
