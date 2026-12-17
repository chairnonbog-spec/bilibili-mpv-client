<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api } from "@/api";

const props = defineProps<{
  src: string;
  alt?: string;
  imgClass?: string;
}>();

const dataUri = ref<string>("");
const loading = ref(true);
const error = ref(false);

let cancelled = false;

async function load() {
  cancelled = false;
  loading.value = true;
  error.value = false;
  if (!props.src) {
    dataUri.value = "";
    loading.value = false;
    return;
  }
  try {
    const uri = await api.proxyImage(props.src);
    if (!cancelled) {
      dataUri.value = uri;
      loading.value = false;
    }
  } catch {
    if (!cancelled) {
      error.value = true;
      loading.value = false;
    }
  }
}

watch(
  () => props.src,
  () => load(),
  { immediate: false }
);

onMounted(load);
onBeforeUnmount(() => {
  cancelled = true;
});
</script>

<template>
  <img
    v-if="dataUri && !error"
    :src="dataUri"
    :alt="alt || ''"
    :class="imgClass"
  />
  <div
    v-else
    :class="['flex items-center justify-center bg-bili-bg text-bili-faint', imgClass]"
  >
    <span v-if="loading" class="text-[11px]">加载中…</span>
    <span v-else class="text-[11px]">🖼</span>
  </div>
</template>
