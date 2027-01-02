# Logos and names of tools and apps

Every tool and app in a list has a picture and a name a person knows (#579,
#643). Nothing is fetched at runtime, and no value from the Mac is ever rendered
as markup.

## Where a picture comes from

| | A tool, a catalog entry | An app, or files of one (`app`) |
| --- | --- | --- |
| First | its mark in the bundled files | the icon of the installed app |
| Then | the icon of an installed app of that name | its mark |
| Last | its first letter on a colour of its own | the same |

`ToolLogo` decides with `chooseLogo` and draws nothing while it does not know, so
no row changes its picture a moment later. It asks only when its row comes near
the screen. Rows that ask in the same moment share one `find_app_icons` call;
the icons are kept in a bounded map while neati is open.

A command line tool (`command`) never gets the icon of an app: Homebrew's `dash`
is a shell, and Dash is another product.

## The bundled marks

| File in `src/lib/assets/logos` | Loaded | A name matches |
| --- | --- | --- |
| `toolLogos.json` | with the first logo on a page | as a tool: whole, by a part of a catalog id, or by the words a sentence starts with. As an app: whole |
| `moreToolLogos.json` | when a name is not in the first file | whole |

A whole name may still carry an edition, a version, a legal form or a piece in
brackets: "Firefox Developer Edition", "python3.12", "Slack (Code Cache)". A mark
of somebody else is worse than a letter, so "Zed Attack Proxy" is not Zed, and a
word that names several products (`NOT_AN_APP`) finds nothing for an app. neati's
own drawing of a place stands in only when none of the names has a mark.

Both files hold `key: [name, colour, art]`, the second under `marks`. Art is the
path of a 24×24 drawing in one colour, or an `<svg>` with colours of its own.
Aliases of the first file are in `toolLogos.ts`; the second brings its own in
`names`, by letters and digits alone, and they may lead to a mark of either file.
Programs of macOS that are no apps, such as WindowServer, are names of the Apple
mark there.

| Source | Version | Licence |
| --- | --- | --- |
| [simple-icons](https://github.com/simple-icons/simple-icons) | 16.42.0 | CC0-1.0, except where its data file notes a `license` for a mark. Some marks of the first file have such terms of their maker, none of the second |
| [@lobehub/icons-static-svg](https://github.com/lobehub/lobe-icons) | 1.107.0 | MIT |
| [devicon](https://github.com/devicons/devicon) | 2.17.0 | MIT |
| neati's own line drawings (`neati-…`) for places that belong to no one app | | |

In the second file these are from devicon: Adobe After Effects, Illustrator,
Photoshop and Premiere Pro, Apache NetBeans, Apache Tomcat, CouchDB, FileZilla,
Heroku, LaTeX, Memcached, Mercurial, Playwright, PowerShell, Safari, Slack,
Spyder, Teleport, Visual Studio and Windows. These are from @lobehub: Adobe,
AWS, Azure, ByteDance, CapCut, Cerebras, Cherry Studio, CodeBuddy, Cohere,
Command Code, Devin, Dify, Doubao, ElevenLabs, Fireworks, Google, Grok Bot,
Groq, Junie, Kilo Code, Langfuse, LlamaIndex, Lovable, Manus, MCP, Meta,
Microsoft, Midjourney, MiniMax, Monica, Moonshot AI, n8n, NotebookLM, oMLX, Open
WebUI, OpenClaw, OpenHands, Pi, Qoder, Replicate, Runway, Suno, Tencent,
Together AI, Unsloth, v0, WorkBuddy, Z.ai, Zapier, Zencoder, Zhipu. Every other
one is from simple-icons. Visual Studio Code in the first file is from devicon.

The MIT notice, which also covers devicon (Copyright (c) 2015 konpa):

```text
MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The licences cover the artwork files. The marks themselves are trademarks of
their owners. neati uses them only to name the tool they belong to, beside its
name, and claims no affiliation or endorsement.

## Readable names

macOS names an app's caches, logs and settings after the app's identifier. A list
says "Orca" for `com.stablyai.orca` and "Orca updater" for
`com.stablyai.orca.ShipIt` (`neati_core::domain::app_names`):

1. the name in the Finder of the installed app with that identifier, and of two
   apps that state the same one the plainest name,
2. the name in `app_names.tsv`, for an app that is not installed any more,
3. the last part of the identifier that says something, or "macOS …" for a part
   of macOS that is no app. This is a guess and never takes the name of an app by
   another maker: `com.othermaker.music` is "Othermaker (music)".

A folder with the plain name of a known or installed app is that app's: `discord`.
Every other folder keeps its own name, such as a log or a crash report.

With the name the backend says whose the files are (`ScanItem.app`). That is
"Orca" for both folders above, and nothing for a part of macOS or for a folder
that may be anybody's. Lists take the app from there and never read it out of a
name.

Only what is shown changes. Ids, owners, paths and `--only` references keep the
folder's own name, because those are compared with the disk. Rows that end up with
the same name say where they are or what they hold.

`app_names.tsv` holds identifier and name, in order and in lower case. Its rows
are facts from the public cask list of [Homebrew](https://formulae.brew.sh/cask/)
(which identifiers an app's files have), with corrections made by hand where an
app has moved to another name or a cask lists a part of another app.

## Rules

- A mark keeps its proportions and colour. One whose colour would vanish on the
  page uses the text colour instead.
- Pass `app` when the row is an app or files of one, and `command` when it is a
  command. Only bundled art goes through `{@html}`; an app's icon is an `<img>`.
- To add a mark, add its record to one of the JSON files and its source to the
  table above, and an alias when neati spells the name differently. A tool from the
  catalog or the page people see first belongs in the first file. Keep the original
  artwork. No chunk may pass 500 KiB, so each file has a limit in
  `brandIcons.test.ts`.
- A mark is for the product of that name. Leave out one that shares only the word.
- Look a new mark of simple-icons up in its data file. Leave it out when a `license`
  other than CC0 is noted there. An installed app shows its own icon anyway.
- To add a name, add its row to `app_names.tsv` where it belongs in the order.
