import { isFocusRingShown } from './focus';

/** Every row that is open, the latest last: Escape closes one at a time. */
const opened: OpenRow[] = [];

/** What opens low in a small window is not left below its edge. */
export function intoView(element: Element): void {
  element.scrollIntoView?.({ block: 'nearest' });
}

/**
 * Which word of a sentence has its choices open, and where the keyboard is
 * (#640). Every sentence has its own, so opening one moves nothing above it.
 * Opened with a key, the focus goes into the choices, and it returns to the
 * word when they close. Create it while a component starts.
 */
export class OpenRow<Name extends string = string> {
  name = $state<Name | null>(null);
  /** What was pressed to open the choices. */
  private word: HTMLElement | null = null;
  private choices: HTMLElement | null = null;
  private openedByKey = false;

  constructor() {
    $effect(() => {
      if (this.name === null) return;
      const row = this as unknown as OpenRow;
      const onkeydown = (event: KeyboardEvent) => {
        if (event.key !== 'Escape' || !this.hears(event)) return;
        event.preventDefault();
        this.close(true);
      };
      opened.push(row);
      window.addEventListener('keydown', onkeydown);
      return () => {
        opened.splice(opened.indexOf(row), 1);
        window.removeEventListener('keydown', onkeydown);
      };
    });
  }

  /** A word was pressed: its choices open, or close if they are. */
  press(name: Name, event: MouseEvent & { currentTarget: HTMLElement }): void {
    if (this.name === name) {
      this.name = null;
      return;
    }
    this.word = event.currentTarget;
    this.show(name, event);
  }

  /** Goes from the open choices to others of the same sentence. */
  show(name: Name, event: MouseEvent): void {
    // A click made with a key or by assistive technology has no click count.
    this.openedByKey = event.detail === 0;
    this.name = name;
  }

  /** The choices are on the page: in view, and with the focus if a key opened them. */
  entered(choices: HTMLElement): void {
    this.choices = choices;
    intoView(choices);
    if (!this.openedByKey) return;
    this.openedByKey = false;
    // They can arrive late; somebody who went on is not called back.
    const at = document.activeElement;
    if (at !== null && at !== document.body && at !== this.word) return;
    const first = choices.querySelector<HTMLElement>('[aria-checked="true"]') ?? choices.querySelector<HTMLElement>('button');
    first?.focus({ preventScroll: true });
  }

  /** Closes the choices. The focus returns to the word if it was in them. */
  close(toWord = false): void {
    const ring = isFocusRingShown();
    const inChoices = this.choices?.contains(document.activeElement) === true;
    const word = this.home();
    this.name = null;
    // Somebody who was elsewhere on the page stays there.
    if (toWord || inChoices) word?.focus({ focusVisible: toWord || ring, preventScroll: !inChoices } as FocusOptions);
  }

  /** The word that was pressed. If a choice took it out of the sentence, another one that opens the same choices. */
  private home(): HTMLElement | null {
    if (this.word?.isConnected !== false) return this.word;
    return this.choices?.closest('section')?.querySelector<HTMLElement>('[aria-expanded="true"]') ?? null;
  }

  /** An open dialog has Escape first, then the sentence with the focus, then what was opened last. */
  private hears(event: KeyboardEvent): boolean {
    if (event.defaultPrevented || document.querySelector('dialog[open]')) return false;
    const sentence = event.target instanceof Element ? event.target.closest('section') : null;
    const here = sentence && opened.findLast((row) => row.home()?.closest('section') === sentence);
    return (here || opened.at(-1)) === (this as unknown as OpenRow);
  }
}
