<script lang="ts">
let {
  label,
  value = $bindable(""),
  error,
  required,
  disabled,
  readonly,
  placeholder,
  multiline,
  mono,
  secret,
  name,
  rows = 3,
}: {
  label: string;
  value?: string;
  error?: string;
  required?: boolean;
  disabled?: boolean;
  readonly?: boolean;
  placeholder?: string;
  multiline?: boolean;
  mono?: boolean;
  secret?: boolean;
  name?: string;
  rows?: number;
} = $props();

const id = $props.id();
let attributes = $derived({
  id,
  name,
  required,
  disabled,
  readonly,
  placeholder,
  class: mono ? "mono" : undefined,
  "aria-invalid": !!error,
  "aria-describedby": error ? id + "-error" : undefined,
});
</script>

<label for={id}>
  {label}
  {#if multiline}
    <textarea {...attributes} bind:value {rows}></textarea>
  {:else}
    <input {...attributes} type={secret ? "password" : undefined} autocomplete={secret ? "off" : undefined} bind:value>
  {/if}
  {#if error}
    <small id={id + "-error"} data-paint="danger">{error}</small>
  {/if}
</label>

<style>
@layer component {
  textarea {
    min-height: 2.8rem;
  }
  input.mono,
  textarea.mono {
    font-family: var(--mono);
    font-size: var(--size);
  }
  [aria-invalid="true"] {
    border-color: var(--danger);
  }
}
</style>
