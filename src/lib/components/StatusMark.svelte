<script lang="ts">
  /** The small dot before a line that needs a look. The words beside it say why. */
  let { tone = 'warning', class: className = 'mr-1.5' }: { tone?: 'warning' | 'success'; class?: string } = $props();
</script>

<i class="status-mark mb-0.5 {tone === 'warning' ? 'text-warning-fill' : 'text-success'} {className}" aria-hidden="true"></i>
