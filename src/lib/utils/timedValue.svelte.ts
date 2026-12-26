/**
 * A value that shows for a while and then goes back to `null`, such as
 * "Copied" (#566). A new value gets its full time, whatever the last one had
 * left. The owner calls `dispose` when it goes away.
 */
export class TimedValue<T> {
  current = $state<T | null>(null);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly durationMs: number) {}

  show(value: T) {
    clearTimeout(this.timer);
    this.current = value;
    this.timer = setTimeout(() => (this.current = null), this.durationMs);
  }

  dispose() {
    clearTimeout(this.timer);
    this.timer = undefined;
  }
}
