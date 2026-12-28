<script lang="ts">
  import { onMount } from 'svelte';
  import { clamp01, mix, runScene } from '../../utils/sceneLoop';
  import CrewMember from '../CrewMember.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /**
   * Twig snips the finished stems and leaves the living one. Git reports no
   * share of this work, so the round repeats while it runs.
   */
  let { agents = [], height = 134 }: { agents?: readonly string[]; height?: number } = $props();

  let stage: HTMLDivElement;
  let actor: HTMLSpanElement;
  let width = $state(600);
  const SIZE = 128;
  const ROUND = 7.4;
  const places = $derived([0.28, 0.525, 0.77].map((share) => share * width));

  onMount(() => {
    width = stage.clientWidth || width;
    const stems = [...stage.querySelectorAll<HTMLElement>('[data-stem]')];
    return runScene(stage, (seconds) => {
      const at = seconds % ROUND;
      const first = places[0] - 98;
      const second = places[2] - 98;
      const x = at < 1.5 ? mix(-SIZE, first, at / 1.5) : at < 2.5 ? first : at < 5.1 ? mix(first, second, (at - 2.5) / 2.6) : at < 6.5 ? second : mix(second, width, (at - 6.5) / 0.9);
      actor.style.transform = `translateX(${x}px)`;
      for (const [snipAt, index] of [[2.05, 0], [5.65, 2]]) {
        const fall = clamp01((at - snipAt) / 0.75);
        stems[index].style.transform = `translate(${fall * 26}px,${fall * fall * 8}px) rotate(${fall * fall * 96}deg)`;
        stems[index].style.opacity = String(Math.min(clamp01(at * 3), 1 - Math.max(0, fall - 0.55) / 0.45));
      }
      // The living stem only sways as Twig walks past it.
      const near = clamp01(1 - Math.abs(at - 3.7) / 0.7);
      stems[1].style.transform = `rotate(${Math.sin(at * 9) * near * 5}deg)`;
      return true;
    }).stop;
  });
</script>

<div bind:this={stage} class="stage" style="height:{height}px" aria-hidden="true" data-scene="prune">
  {#each places as left, index (index)}
    <span data-stem class={index === 1 ? 'living' : ''} style="left:{left - 30}px">
      <svg viewBox="0 0 60 84" width="60" height="84"><path d="M30 84C30 62 24 50 30 26" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" /><path d="M29 60C20 58 14 52 12 44C22 44 28 50 29 60zM28 46C36 45 44 40 47 32C37 31 30 36 28 46z" fill="currentColor" /></svg>
      <span class="flower"><ToolLogo names={[agents[index % Math.max(1, agents.length)] ?? 'git']} size={26} /></span>
    </span>
  {/each}
  <span bind:this={actor} class="actor" style="transform:translateX(-{SIZE}px)"><CrewMember who="twig" motion="work" active size={SIZE} /></span>
</div>

<style>
  .stage { position: relative; overflow: hidden; border-bottom: 1.5px solid hsl(var(--foreground)); contain: strict; }
  [data-stem] { position: absolute; bottom: -1px; width: 60px; height: 84px; transform-origin: 50% 100%; color: #b08a4a; }
  .living { color: #4fa35a; }
  .flower { position: absolute; left: 17px; top: -2px; }
  .actor { position: absolute; bottom: -7px; left: 0; }
</style>
