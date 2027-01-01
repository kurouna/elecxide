<script lang="ts">
  import Row from './Row.svelte'

  interface Item { id: number; name: string }
  let { items }: { items: Item[] } = $props()
  let open = $state(true)
</script>

<!-- 一覧 -->
<svelte:head><title>一覧</title></svelte:head>

{#if items.length > 1 && open}
  <button class="main {open ? 'on' : "off"}" disabled={items.length < 2} onclick={() => (open = !open)}>
    閉じる
  </button>
  {#each items as item, i (item.id)}
    <Row {...item} {i} on:select={(e) => { if (e.detail > 1) { open = false } }} />
  {:else}
    <p>なし</p>
  {/each}
{:else if items.length === 0}
  {@html `<b>${items.length}</b>`}
{/if}

<style>
  .main { color: red; }
</style>
