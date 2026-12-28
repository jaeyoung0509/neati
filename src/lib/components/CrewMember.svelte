<script lang="ts">
  import { onMount } from 'svelte';
  import { CREW_STRIPS, type CrewName, type CrewMotion } from '../utils/crew';
  import { observeMotion } from '../utils/motionVisibility';

  /**
   * One clay crew member: a baked strip of 12 frames stepped by CSS, so a
   * moving one costs a compositor transform and a still one costs nothing.
   * It moves only while asked to, on screen and with motion allowed.
   */
  interface Props {
    who: CrewName;
    size?: number;
    motion?: CrewMotion;
    active?: boolean;
    flip?: boolean;
    class?: string;
  }

  let { who, size = 26, motion = 'idle', active = false, flip = false, class: className = '' }: Props = $props();
  let element: HTMLSpanElement;
  let allowed = $state(false);
  onMount(() => observeMotion(element, (next) => { allowed = next; }));
</script>

<span
  bind:this={element}
  class="crew {className}"
  data-crew={who}
  data-moving={active && allowed ? motion : undefined}
  style="width:{size}px;height:{size}px;{flip ? 'transform:scaleX(-1);' : ''}"
  aria-hidden="true"
>
  <i style="background-image:url({CREW_STRIPS[who][motion]})"></i>
</span>

<style>
  .crew { display: inline-block; flex: none; overflow: hidden; }
  i { display: block; width: 1200%; height: 100%; background-size: 100% 100%; }
  [data-moving] > i { will-change: transform; animation: strip 1.8s steps(12) infinite; }
  [data-moving='work'] > i { animation-duration: 0.7s; }
  @keyframes strip { to { transform: translateX(-100%); } }
</style>
