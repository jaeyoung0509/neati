<script lang="ts">
  import { onMount } from 'svelte';
  import crate from '../../assets/crew/crate.png';
  import { clamp01, mix, runScene, smooth } from '../../utils/sceneLoop';
  import CrewMember from '../CrewMember.svelte';
  import ToolLogo from '../ToolLogo.svelte';

  /**
   * Bricks carries crates of build output out of the page. The backend reports
   * no share of this work, so it repeats while the work runs and claims none.
   */
  let { names = [], height = 134 }: { names?: readonly (string | null | undefined)[]; height?: number } = $props();

  let stage: HTMLDivElement;
  let actor: HTMLSpanElement;
  let width = $state(600);
  const SIZE = 128;
  const TRIP = 2.05;
  const HOMES = [[-34, -33], [12, -33], [-34, 0], [12, 0]];

  onMount(() => {
    width = stage.clientWidth || width;
    const from = 40;
    const to = Math.max(120, width * 0.5);
    const crates = [...stage.querySelectorAll<HTMLElement>('[data-crate]')];
    return runScene(stage, (seconds) => {
      const trip = Math.floor(seconds / TRIP) % HOMES.length;
      const at = (seconds / TRIP) % 1;
      crates.forEach((node, index) => {
        const [homeX, homeY] = HOMES[index];
        let x = from + homeX;
        let y = homeY + 6;
        let turn = 0;
        // A new load fades in once the last crate of a round has left.
        let shown = index < trip ? 0 : trip === 0 ? clamp01(at * 6) : 1;
        if (index === trip) {
          const lift = smooth((at - 0.05) / 0.12);
          x = mix(from + homeX, from, lift);
          y = mix(homeY + 6, -1, lift) - Math.abs(Math.sin(seconds * 9)) * 2 * lift;
          if (at > 0.17) x = mix(from, to, (at - 0.17) / 0.36);
          if (at > 0.53) {
            const thrown = (at - 0.53) / 0.24;
            x = to + thrown * (width - to + 60);
            y = -Math.sin(clamp01(thrown) * 3.1) * 62 + thrown * 10;
            turn = thrown * 220;
            shown = thrown > 1 ? 0 : 1;
          }
        }
        node.style.transform = `translate(${x}px,${y}px) rotate(${turn}deg)`;
        node.style.opacity = String(shown);
        node.style.zIndex = index === trip ? '2' : '0';
      });
      const x = at < 0.17 ? from : at < 0.53 ? mix(from, to, (at - 0.17) / 0.36) : at < 0.62 ? to : mix(to, from, (at - 0.62) / 0.36);
      actor.style.transform = `translateX(${x}px) scaleX(${at > 0.62 ? -1 : 1})`;
      return true;
    }).stop;
  });
</script>

<div bind:this={stage} class="stage" style="height:{height}px" aria-hidden="true" data-scene="crates">
  {#each HOMES as home, index (index)}
    <span data-crate style="width:{SIZE}px;height:{SIZE}px;transform:translate({40 + home[0]}px,{home[1] + 6}px)">
      <img src={crate} alt="" width={SIZE} height={SIZE} draggable="false" />
      <span class="stamp"><ToolLogo {names} size={17} /></span>
    </span>
  {/each}
  <span bind:this={actor} class="actor" style="transform:translateX(40px)"><CrewMember who="bricks" motion="work" active size={SIZE} /></span>
</div>

<style>
  .stage { position: relative; overflow: hidden; border-bottom: 1.5px solid hsl(var(--foreground)); contain: strict; }
  .stage > * { position: absolute; bottom: -7px; left: 0; }
  [data-crate] { transform-origin: 62% 72%; }
  .stamp { position: absolute; left: 71px; top: 80px; transform: skewY(9deg) scaleX(0.86); }
  .actor { z-index: 1; }
</style>
