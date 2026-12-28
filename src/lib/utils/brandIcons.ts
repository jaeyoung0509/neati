/**
 * The products neati names, and the spellings its providers, integrations and
 * data use for them. Their marks come from the bundled logo set
 * (`toolLogos.ts`); this table only says which product a spelling means.
 */
export const BRAND_IDENTITIES = {
  antigravity: { label: 'Antigravity', aliases: ['google-antigravity', 'antigravity-ide'] },
  claude: { label: 'Claude', aliases: ['anthropic', 'anthropic-api', 'claude-code', 'claude-cli'] },
  codex: { label: 'OpenAI Codex', aliases: ['openai', 'openai-api', 'codex-cli', 'openai-codex'] },
  copilot: { label: 'GitHub Copilot', aliases: ['github-copilot', 'copilot-cli'] },
  cursor: { label: 'Cursor', aliases: ['cursor-ide', 'cursor-agent', 'cursor-cli'] },
  docker: { label: 'Docker', aliases: ['docker-desktop'] },
  gemini: { label: 'Gemini', aliases: ['google-gemini', 'gemini-cli'] },
  grok: { label: 'Grok', aliases: ['grok-build', 'grok-cli', 'xai', 'xai-api'] },
  huggingface: { label: 'Hugging Face', aliases: ['hugging-face', 'hf', 'huggingface-hub'] },
  lmstudio: { label: 'LM Studio', aliases: ['lm-studio'] },
  mlx: { label: 'Apple MLX', aliases: ['apple-mlx', 'ml-explore'] },
  npm: { label: 'npm', aliases: ['npm-cli'] },
  ollama: { label: 'Ollama', aliases: [] },
  opencode: { label: 'OpenCode', aliases: ['open-code', 'opencode-cli'] },
  openrouter: { label: 'OpenRouter', aliases: ['open-router', 'openrouter-ai'] },
  vite: { label: 'Vite', aliases: ['vitejs'] },
  vscode: { label: 'Visual Studio Code', aliases: ['vs-code', 'visual-studio-code', 'vscode-ide'] },
  neati: { label: 'neati', aliases: ['neati-app'] },
} as const satisfies Record<string, { label: string; aliases: readonly string[] }>;

export type BrandIdentity = keyof typeof BRAND_IDENTITIES;

/** Case- and separator-insensitive lookup key for ids and aliases. */
export function normalizeBrandKey(raw: string): string {
  return raw.trim().toLowerCase().replace(/[\s_]+/g, '-');
}

const identityByKey: Map<string, BrandIdentity> = new Map();
for (const [identity, record] of Object.entries(BRAND_IDENTITIES)) {
  for (const candidate of [identity, ...record.aliases]) {
    const key = normalizeBrandKey(candidate);
    if (!identityByKey.has(key)) identityByKey.set(key, identity as BrandIdentity);
  }
}

/**
 * Maps a provider id, integration id or display name onto a product.
 * Case-insensitive, whitespace- and underscore-tolerant, `null` when unknown.
 */
export function resolveBrandIdentity(raw: string | null | undefined): BrandIdentity | null {
  if (typeof raw !== 'string') return null;
  const key = normalizeBrandKey(raw);
  return key.length === 0 ? null : identityByKey.get(key) ?? null;
}
