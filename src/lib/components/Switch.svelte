<script lang="ts">
  interface Props {
    checked: boolean;
    disabled?: boolean;
    ariaLabel: string;
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = false,
    disabled = false,
    ariaLabel,
    onchange,
  }: Props = $props();

  function handleChange(event: Event) {
    if (disabled) return;
    const target = event.target as HTMLInputElement;
    onchange?.(target.checked);
  }
</script>

<label
  class="relative inline-flex items-center select-none {disabled ? 'cursor-not-allowed opacity-50' : 'cursor-pointer'}"
>
  <input
    type="checkbox"
    {checked}
    {disabled}
    aria-label={ariaLabel}
    onchange={handleChange}
    class="sr-only peer"
  />
  <div
    class="relative h-5 w-[34px] rounded-full bg-muted-foreground/45 transition-colors duration-fast ease-out peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-1 peer-focus-visible:ring-offset-background peer-checked:bg-switch"
  >
    <div class="thumb absolute top-0.5 left-0.5 h-4 w-4 rounded-full bg-white shadow-sm {checked ? 'translate-x-3.5' : ''}"></div>
  </div>
</label>

<style>
  .thumb { transition: translate 260ms var(--ease-spring), width var(--duration-fast) var(--ease-out-cubic); }
  /* It gives a little under the finger. */
  label:active .thumb { width: 19px; }
</style>
