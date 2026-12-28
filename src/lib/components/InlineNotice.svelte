<script lang="ts">
  import { X } from '@lucide/svelte';
  import { usePageHeaderSlot } from '../utils/pageHeaderSlot.svelte';
  import Button from './Button.svelte';
  import CrewMember from './CrewMember.svelte';

  /**
   * How neati says that something happened: in ink, with one small coloured
   * mark. On a page, whoever works there brings a failure or a result; a
   * caution or a note needs no face. `plain` drops the ground and the face for
   * use inside a card, a dialog or a form.
   */
  interface Props {
    variant?: 'info' | 'warning' | 'destructive' | 'success';
    title?: string;
    message: string;
    plain?: boolean;
    onDismiss?: () => void;
    actionLabel?: string;
    onAction?: () => void;
    class?: string;
  }

  let {
    variant = 'info',
    title,
    message,
    plain = false,
    onDismiss,
    actionLabel,
    onAction,
    class: className = '',
  }: Props = $props();

  const marks = {
    info: 'text-muted-foreground',
    warning: 'text-[hsl(var(--warning-fill))]',
    destructive: 'text-destructive',
    success: 'text-success',
  };

  const slot = usePageHeaderSlot();
  let who = $derived(!plain && (variant === 'destructive' || variant === 'success') ? slot?.crew : undefined);
</script>

<div
  role={variant === 'destructive' ? 'alert' : 'status'}
  class="flex items-center gap-3 text-body {plain ? 'enter-fade' : 'enter-menu rounded-xl bg-foreground/[0.045] py-2.5 pr-2.5 pl-3.5'} {className}"
>
  {#if who}
    <span class="relative -my-1 -ml-1 flex-none">
      <CrewMember {who} size={36} />
      <i class="status-mark absolute right-0 bottom-0.5 {marks[variant]}" aria-hidden="true"></i>
    </span>
  {:else}
    <i class="status-mark {marks[variant]}" aria-hidden="true"></i>
  {/if}
  <div class="min-w-0 flex-1 break-words">
    {#if title}<p class="text-foreground">{title}</p>{/if}
    <p class={title ? 'text-meta text-muted-foreground' : 'text-foreground'}>{message}</p>
  </div>
  {#if actionLabel && onAction}<Button variant="secondary" size="xs" onclick={onAction}>{actionLabel}</Button>{/if}
  {#if onDismiss}
    <Button variant="ghost" size="icon" class="h-7 w-7 text-muted-foreground" onclick={onDismiss} aria-label="Dismiss notice" title="Dismiss notice">
      <X size={14} strokeWidth={1.6} aria-hidden="true" />
    </Button>
  {/if}
</div>
