/**
 * Work several consumers share: it starts with the first, stops with the last,
 * and each release counts once, so one page closing twice cannot stop another.
 * The first consumer's arguments decide how the work runs until it stops.
 */
export class SharedSubscription<Args extends unknown[] = []> {
  private holders = 0;
  private stop: (() => void) | null = null;

  constructor(private readonly start: (...args: Args) => () => void) {}

  get active(): boolean {
    return this.holders > 0;
  }

  hold(...args: Args): () => void {
    this.holders += 1;
    if (this.holders === 1) this.stop = this.start(...args);
    let held = true;
    return () => {
      if (!held) return;
      held = false;
      this.holders -= 1;
      if (this.holders > 0) return;
      this.stop?.();
      this.stop = null;
    };
  }
}
