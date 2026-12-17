import { defineStore } from "pinia";
import { ref } from "vue";
import { api } from "@/api";
import type { AppSettings, InterpMode } from "@/types";

const DEFAULT_SETTINGS: AppSettings = {
  defaultQuality: 80,
  defaultVolume: 80,
  defaultSpeed: 1,
  interpMode: "off",
  targetFps: 60,
  danmakuEnabled: true,
  danmakuOpacity: 1,
  danmakuScale: 1,
  danmakuDensity: 100,
  danmakuBlockTypes: [],
  danmakuDisplayArea: 100,
  qualityEnhancer: "off",
};

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<AppSettings>({ ...DEFAULT_SETTINGS });
  const loaded = ref(false);
  let loadPromise: Promise<void> | null = null;

  function load() {
    if (loadPromise) return loadPromise;
    loadPromise = (async () => {
      try {
        const remote = await api.getSettings();
        settings.value = { ...DEFAULT_SETTINGS, ...remote };
      } catch {
        settings.value = { ...DEFAULT_SETTINGS };
      }
      loaded.value = true;
    })();
    return loadPromise;
  }

  async function update(patch: Partial<AppSettings>) {
    settings.value = { ...settings.value, ...patch };
    await api.saveSettings(settings.value);
  }

  async function setInterpMode(mode: InterpMode) {
    await update({ interpMode: mode });
  }

  return { settings, loaded, load, update, setInterpMode };
});
