<script setup lang="ts">
import { ref } from 'vue'
import Card from './Card.vue'

const count = ref<number>(0)
function add(step: number) {
  count.value += step // 足す
}
</script>

<template>
  <!-- 一覧 -->
  <div class="list" v-if="count > 1 && items.length < 10">
    <Card v-for="(item, i) in items" :key="item.id" :class="{ active: i > 3 }" @click="add(2)">
      <template #title="{ text }">{{ text.trim() }}</template>
      {{ item.price < 100 ? '安い' : `高い ${item.price}` }}
    </Card>
  </div>
</template>

<style lang="scss" scoped>
$gap: 8px;
.list { padding: $gap; color: #ff8800; }
</style>
