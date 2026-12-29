<script lang="ts">
  import { ChevronLeft, CircleArrowUp, Search, Settings } from '@lucide/svelte';
  import CrewMember from '../../lib/components/CrewMember.svelte';
  import MenuIcon from '../../lib/components/MenuIcon.svelte';
  import PreviewModeIndicator from '../../lib/components/PreviewModeIndicator.svelte';
  import { SECTIONS, type SectionDef, type SectionId } from '../../lib/utils/dashboardNavigation';
  import { findSettings, settingsPageStore, type SettingsPage } from '../../lib/stores/settingsPage.svelte';

  /**
   * The glass sidebar (#579): Home, the four crew members and Settings. One
   * pill slides to the open destination; Settings slides the list sideways to
   * its own pages instead of adding a second column. Only the crew is clay;
   * everything else is a line icon. Pointing at a row moves its figure: a member
   * gets to work, an icon acts out what it stands for.
   */
  interface Props {
    current: SectionId;
    isAvailable: (section: SectionDef) => boolean;
    /** What a member has found, in a few characters. */
    notes: Partial<Record<SectionId, string>>;
    working?: SectionId | null;
    /** A newer release a check found, waiting to be installed (#598). */
    updateVersion?: string;
    onOpenUpdate?: () => void;
    onSelect: (section: SectionDef) => void;
    onBack: () => void;
  }

  let { current, isAvailable, notes, working = null, updateVersion, onOpenUpdate, onSelect, onBack }: Props = $props();

  const home = SECTIONS.find((section) => section.id === 'home')!;
  const settings = SECTIONS.find((section) => section.id === 'settings')!;
  const crew = SECTIONS.filter((section) => section.crew);

  let inSettings = $derived(current === 'settings');
  let query = $state('');
  let found = $derived(findSettings(query));
  let pointed = $state<SectionId | null>(null);

  let mainList = $state<HTMLElement>();
  let settingsList = $state<HTMLElement>();
  let mainPill = $state<HTMLElement>();
  let settingsPill = $state<HTMLElement>();

  /** Puts a list's pill behind its open row; hidden when that row is not listed. */
  function place(list: HTMLElement | undefined, pill: HTMLElement | undefined) {
    if (!list || !pill) return;
    const row = list.querySelector<HTMLElement>("[aria-current='page']");
    pill.style.opacity = row ? '1' : '0';
    if (!row) return;
    pill.style.height = `${row.offsetHeight}px`;
    pill.style.transform = `translateY(${row.offsetTop}px)`;
  }

  $effect(() => {
    void current;
    place(mainList, mainPill);
  });
  $effect(() => {
    void settingsPageStore.current;
    void found;
    void inSettings;
    place(settingsList, settingsPill);
  });

  function openPage(page: SettingsPage) {
    settingsPageStore.current = page;
  }

  function leaveSettings() {
    query = '';
    onBack();
  }
</script>

<div class="relative min-h-0 flex-1">
  <nav
    bind:this={mainList}
    class="side-list absolute inset-0 flex flex-col px-2.5 pb-3"
    data-away={inSettings ? 'left' : undefined}
    inert={inSettings}
    aria-label="Main Navigation"
  >
    <span bind:this={mainPill} class="side-pill mx-2.5" style="opacity:0" aria-hidden="true"></span>
    {@render entry(home)}
    <div class="mt-2 space-y-0.5">
      {#each crew as section (section.id)}{@render entry(section)}{/each}
    </div>
    <div class="mt-auto space-y-1">
      <PreviewModeIndicator />
      {#if updateVersion}
        <button
          type="button"
          class="no-drag enter-fade flex min-h-9 w-full items-center gap-2 rounded-lg bg-foreground/[0.06] py-1 pr-2.5 pl-1 text-left text-body text-foreground hover:bg-foreground/[0.1] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring [&>.menu-icon]:w-9 [&>.menu-icon]:justify-center"
          onclick={onOpenUpdate}
          title={`neati ${updateVersion} is ready to install`}
        >
          <MenuIcon icon={CircleArrowUp} move="hop" size={18} /><span class="min-w-0 truncate">Update to {updateVersion}</span>
        </button>
      {/if}
      {@render entry(settings)}
    </div>
  </nav>

  <nav
    bind:this={settingsList}
    class="side-list absolute inset-0 flex flex-col overflow-y-auto px-2.5 pb-3"
    data-away={inSettings ? undefined : 'right'}
    inert={!inSettings}
    aria-label="Settings pages"
  >
    <span bind:this={settingsPill} class="side-pill mx-2.5" style="opacity:0" aria-hidden="true"></span>
    <button
      type="button"
      class="side-item no-drag relative flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-body text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      onclick={leaveSettings}
    >
      <MenuIcon icon={ChevronLeft} move="leave" />Back
    </button>
    <label class="no-drag relative my-1.5 flex h-8 shrink-0 items-center gap-2 rounded-lg bg-foreground/[0.06] px-2.5 text-muted-foreground focus-within:ring-2 focus-within:ring-ring">
      <Search size={14} strokeWidth={1.6} aria-hidden="true" />
      <input
        type="search"
        bind:value={query}
        placeholder="Search"
        aria-label="Search settings"
        class="w-full min-w-0 bg-transparent text-body text-foreground outline-none placeholder:text-muted-foreground"
      />
    </label>
    {#each found as group (group.label)}
      <p class="px-2.5 pt-3 pb-1 text-caption text-muted-foreground">{group.label}</p>
      {#each group.pages as page (page.id)}
        {@const active = settingsPageStore.current === page.id}
        <button
          type="button"
          class="side-item no-drag relative flex h-8 w-full shrink-0 items-center gap-2.5 rounded-lg px-2.5 text-body focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring {active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground'}"
          aria-current={active ? 'page' : undefined}
          onclick={() => openPage(page.id)}
        >
          <MenuIcon icon={page.icon} move={page.move} />{page.label}
        </button>
      {/each}
    {:else}
      <p class="px-2.5 pt-3 text-meta text-muted-foreground" role="status">No setting matches “{query}”.</p>
    {/each}
  </nav>
</div>

{#snippet entry(section: SectionDef)}
  {@const available = isAvailable(section)}
  {@const active = current === section.id}
  {@const busy = working === section.id}
  <button
    type="button"
    class="side-item no-drag relative grid w-full min-h-9 grid-cols-[36px_minmax(0,1fr)] items-center gap-2 rounded-lg py-1 pr-2.5 pl-1 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-45 [&>.menu-icon]:justify-self-center {active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground'}"
    disabled={!available}
    aria-current={active ? 'page' : undefined}
    aria-label={notes[section.id] ? `${section.label}, ${notes[section.id]}` : section.label}
    title={available ? undefined : `${section.label} is unavailable on this platform`}
    data-section={section.id}
    onclick={() => onSelect(section)}
    onpointerenter={() => (pointed = section.id)}
    onpointerleave={() => (pointed = null)}
    onfocus={() => (pointed = section.id)}
    onblur={() => (pointed = null)}
  >
    {#if section.crew}
      <CrewMember
        who={section.crew.who}
        size={36}
        active={active || pointed === section.id || busy}
        motion={busy || pointed === section.id ? 'work' : 'idle'}
      />
    {:else}
      <MenuIcon icon={section.id === 'home' ? 'home' : Settings} move="turn" size={18} />
    {/if}
    <span class="min-w-0 flex-1">
      <span class="block truncate text-body leading-[1.15rem] text-foreground">{section.label}</span>
      {#if section.crew}
        <span class="flex items-baseline gap-2 text-caption leading-4">
          <span class="min-w-0 flex-1 truncate">{section.crew.name}</span>
          {#if notes[section.id]}<span class="shrink-0 tabular-nums">{notes[section.id]}</span>{/if}
        </span>
      {/if}
    </span>
  </button>
{/snippet}
