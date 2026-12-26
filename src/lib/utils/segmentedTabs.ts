interface SegmentedTabItem {
  id: string;
  disabled?: boolean;
}

export function handleSegmentedTabKeydown(
  event: KeyboardEvent,
  currentIndex: number,
  tabs: readonly SegmentedTabItem[],
  tablist: Pick<HTMLElement, 'querySelectorAll'> | null,
  onSelect: (id: string) => void,
) {
  if (tabs.length === 0) return;

  // A disabled tab cannot take focus, so arrows step over it (#548).
  const enabled = tabs.flatMap((tab, index) => (tab.disabled ? [] : [index]));
  if (enabled.length === 0) return;
  const position = enabled.indexOf(currentIndex);

  let nextIndex: number;
  if (event.key === 'ArrowRight') {
    nextIndex = enabled[(position + 1) % enabled.length];
  } else if (event.key === 'ArrowLeft') {
    nextIndex = enabled[(position - 1 + enabled.length) % enabled.length];
  } else if (event.key === 'Home') {
    nextIndex = enabled[0];
  } else if (event.key === 'End') {
    nextIndex = enabled[enabled.length - 1];
  } else {
    return;
  }

  event.preventDefault();
  const nextTab = tabs[nextIndex];
  if (!nextTab) return;

  onSelect(nextTab.id);
  tablist?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[nextIndex]?.focus();
}
