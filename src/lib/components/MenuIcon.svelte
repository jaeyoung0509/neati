<script lang="ts" module>
  /** How a menu icon moves while its row is pointed at or focused (#579). */
  export type IconMove = 'hop' | 'turn' | 'spin' | 'back' | 'ring' | 'sway' | 'nudge' | 'leave';
</script>

<script lang="ts">
  import type { IconComponent } from '../models/icons';

  /**
   * A line icon that acts out what it stands for: the roof lifts and the door
   * opens, the gear turns, the bell rings. Transforms only, and only on the
   * pointed row, so a resting menu costs nothing.
   */
  interface Props {
    /** `home` draws neati's own house, whose parts move apart. */
    icon: IconComponent | 'home';
    move?: IconMove;
    size?: number;
  }

  let { icon, move = 'hop', size = 16 }: Props = $props();
</script>

<span class="menu-icon" data-move={icon === 'home' ? 'house' : move} aria-hidden="true">
  {#if icon === 'home'}
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
      <path d="M5 11.5V18a2.5 2.5 0 0 0 2.5 2.5h9A2.5 2.5 0 0 0 19 18v-6.5" />
      <path class="door" d="M10 20.5V16a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v4.5" />
      <path class="roof" d="M2.8 11.2 10.7 4a2 2 0 0 1 2.6 0l7.9 7.2" />
    </svg>
  {:else}
    {@const Icon = icon}
    <Icon {size} strokeWidth={1.6} />
  {/if}
</span>

<style>
  .menu-icon { display: inline-flex; flex: none; transition: transform 420ms var(--ease-spring); }
  .menu-icon path { transform-box: fill-box; transition: transform 380ms var(--ease-spring); }
  .door { transform-origin: 0 50%; }

  :global(:is(button, a):is(:hover, :focus-visible)) > .menu-icon {
    &[data-move='house'] .roof { transform: translateY(-2.4px) rotate(-5deg); }
    &[data-move='house'] .door { transform: scaleX(0.4); }
    &[data-move='hop'] { animation: icon-hop 460ms var(--ease-out-cubic); }
    &[data-move='turn'] { transform: rotate(90deg); }
    &[data-move='spin'] { transform: rotate(180deg); }
    &[data-move='back'] { transform: rotate(-50deg); }
    &[data-move='sway'] { transform: rotate(-14deg) scale(1.08); }
    &[data-move='nudge'] { transform: translateX(3px); }
    &[data-move='leave'] { transform: translateX(-3px); }
    &[data-move='ring'] { transform-origin: 50% 10%; animation: icon-ring 620ms var(--ease-out-cubic); }
  }
  @keyframes icon-hop { 35% { transform: translateY(-4px) scale(1.06); } 70% { transform: translateY(0) scale(1.04, 0.94); } }
  @keyframes icon-ring { 20% { transform: rotate(16deg); } 45% { transform: rotate(-12deg); } 70% { transform: rotate(6deg); } }
</style>
