# AI accounts, usage and alerts

Part of the [engineering guide](../../AGENTS.md). Read before touching a provider, an account or a usage alert.

## Providers, usage and alerts

- Never read or expose OAuth credential files directly. Prefer an official CLI
  or API flow. Keep provider secrets in Rust, return only derived usage data,
  and use the OS keychain if persistence is introduced. Never log tokens.
- Claude Code usage (#531, owner direction November 29, 2026) comes only from
  the official CLI: `claude -p /usage --output-format json` with no session
  persistence, tools, MCP servers, setting sources or hooks, run from `/`
  under a timeout. neati never reads Claude's Keychain item or credential
  files, and an unreadable answer is a typed failure, never a percentage.
  Only when `/usage` states no limit, `claude auth status` is asked whether the
  CLI is signed out (#577); neati reads `loggedIn` and nothing else from it.
  Per account (#579, owner direction December 28, 2026): every extra Claude
  and Codex profile folder the person confirmed (`ai_tool_profiles`) is asked
  through the same official CLI and arguments with `CLAUDE_CONFIG_DIR` or
  `CODEX_HOME` set to that folder and inherited sign-in variables removed.
  The folder is validated again right before use and neati opens nothing in
  it. At most three accounts run at once, in the same collection, cache and
  single flight as the default account; there is no timer of their own. The
  provider's own fields stay the default account and extra ones are
  `AiProviderUsage.accounts`. One account's failure is its own typed status,
  its label comes from the person or the folder name, never from the account,
  and a profile change drops the cached usage. Other tools report none.
- Every limit says what it stops (`UsageWindow.scope`, #642): the account, one
  model or credits. An account is stopped while a limit of its plan is spent and
  it does not go on with credits. It is back when **all** of those have reset, so
  the latest time counts, and one without a time promises nothing. A model's own
  limit stops that model only. An account whose tool limits only its models goes
  on while one of them has room. Across accounts the earliest return counts. Less
  than all is never rounded to 100%, and a spent limit whose reset has passed is
  no reading any more.
- Nothing is said of every account unless every one was read. One in use whose
  limit has just reset, or whose tool states none, was not, and neither was one
  that was just added or whose tool was just turned on. While a limit was not
  read, the best account has the most room "neati knows of"; a tool that states no
  limit has none to compare. Home asks no tool, so it speaks only of readings that
  are at most five minutes old (`usageStore.current`).
- Limits reset while a screen is open and no tool answers, so what shows them
  takes the clock (`now`) of its page.
- `src/lib/utils/usageAccounts.ts` is the one place for that rule. Home, Usage and
  the Quick Panel show the same account the same way because
  `src/test/usageAccounts.test.ts` checks each case on all three. Add a case
  there, not a condition in a view.
- "Not installed" means the program was not found. Any other failure is a typed
  status of its own (`map_error_to_usage`), and an account is listed by its own
  state, also when the default one is missing (#642). An answer without a limit
  in it was not read either, and the command line lists such a tool as `not read`.
- An account that was removed leaves the screen at once. A change of tools or
  accounts during a collection is asked again when that one ends, and an answer
  to the old question is not shown (#642).
- Opening an account (#590) starts the tool with the one variable that names the
  confirmed folder, in Terminal through a private script that removes itself, or
  in place for `neati ai open`. neati copies no credential and does not change
  which account is signed in elsewhere. Quote the folder for the shell and refuse
  a name with control characters.
- Usage alerts (#536, owner direction November 29, 2026) are opt-in
  notifications (`NeatiSettings.usage_alerts`, off by default) from the
  cached usage snapshot only: a window at or above 90% (once per provider,
  window and reset time), the stated reset of a window last seen there
  (known from that time, never from a new reading), and a free limit reset
  expiring within a day. Only the desktop app checks, every 5 minutes,
  through `AiService::cached_usage_snapshot`; a check never starts a
  collection or a provider CLI, and the CLI never schedules. The rule is the
  pure `usage_alerts::decide::due`; sent keys and last-seen windows live in a
  bounded `usage-alerts.json`, and a missing or corrupt file reads as empty.
  Extra accounts (#579, owner direction December 28, 2026) follow the same
  rule with the account id in the key and its label in the text; a key without
  an account is the default account, and a removed account is not watched.
  Turning alerts on asks for notification permission; a refusal only
  silences them.
