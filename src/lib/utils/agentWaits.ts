import type { AgentWait } from '../models/types';

/** What an agent wants, in the words the app uses everywhere. */
export function waitSentence(wait: AgentWait): string {
  switch (wait.kind) {
    case 'approval': return `${wait.tool_name} needs your permission`;
    case 'input': return `${wait.tool_name} has a question`;
    case 'answered': return `${wait.tool_name} has finished`;
  }
}

/** "storefront · 3 min" */
export function waitFacts(wait: AgentWait, nowSeconds: number): string {
  const minutes = Math.floor(Math.max(0, nowSeconds - wait.since) / 60);
  const since = minutes < 1 ? 'just now' : minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h`;
  return `${wait.project} · ${since}`;
}
