<script lang="ts">
let {
  size = 20,
}: {
  size?: number;
} = $props();
</script>

<svg
  width={size}
  height={size}
  style:width={size / 16 + "rem"}
  style:height={size / 16 + "rem"}
  viewBox="0 0 32 32"
  aria-hidden="true"
>
  <rect x="1" y="1" width="30" height="30" rx="7.5" fill="var(--panel)" stroke="var(--edge)" stroke-width="1.5" />
  <path
    d="M7.5 10L11.2 22.5L16 15.8L20.8 22.5L24.5 10"
    fill="none"
    stroke="var(--ink)"
    stroke-width="2.75"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
  <path d="M16 7.2L18.5 9.7L16 12.2L13.5 9.7Z" fill="var(--accent)" />
</svg>
