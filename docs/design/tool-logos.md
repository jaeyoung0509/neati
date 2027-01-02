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
| [simple-icons](https://github.com/simple-icons/simple-icons) | 16.42.0 | CC0-1.0, except where its data file notes a `license` for a mark. Some marks of the first file have such [terms of their maker](#marks-with-terms-of-their-maker), none of the second |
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

### Marks with terms of their maker

simple-icons notes a licence of the maker for 44 marks of the first file. For 17
of them it is MIT, Apache-2.0, BSD-3-Clause, CC0-1.0 or Unlicense. The other 27
ask for credit or more and are listed here. Each keeps the licence in its row,
also in the form neati ships, and neati's own licence does not cover it.

The name leads to the page of its maker, as read in January 2027. Where that page
and the data file of simple-icons differ, the page counts and the row names both.
"Not stated" means that neither says who made the logo; the copyright line of the
page follows where it has one.

All 27 are changed drawings. simple-icons turns a logo into one path in one colour
and scales it to a 24×24 view box in its own proportions. neati keeps that, and
uses the text colour on a dark page where the mark would vanish.

| Mark | Made by | Licence | Changed |
| --- | --- | --- | --- |
| [Android](https://developer.android.com/distribute/marketing-tools/brand-guidelines) | Google | [CC BY 3.0][by-3] | one colour, 24×24 |
| [Angular](https://angular.dev/press-kit) | not stated; page © Google | [CC BY 4.0][by-4] | one colour, 24×24; text colour on a dark page |
| [CocoaPods](https://github.com/CocoaPods/shared_resources#license) | Andy Myers and the CocoaPods Dev team | [CC BY-NC 4.0][by-nc-4] | one colour, 24×24 |
| [fish shell](https://github.com/fish-shell/fish-shell/blob/master/doc_src/license.rst) | not stated; fish © Axel Liljencrantz and the fish-shell contributors | [GPL-2.0-only][gpl-2], noted by simple-icons for the logo and by its maker for the shell | one colour, 24×24 |
| [Flatpak](https://flatpak.org/press) | not stated; page © Flatpak Team | [CC BY 3.0][by-3] | one colour, 24×24 |
| [Forgejo](https://codeberg.org/forgejo/meta/src/branch/readme/branding/README.md#logo) | Caesar Schinas | [CC BY-SA 4.0][by-sa-4] | 24×24, from the maker's one-colour file |
| [Git](https://git-scm.com/community/logos) | Jason Long | [CC BY 3.0][by-3] | one colour, 24×24 |
| [GNU Emacs](https://github.com/emacs-mirror/emacs/blob/master/etc/images/icons/README) | Nicolas Petton; © Free Software Foundation | [GPL-3.0-or-later][gpl-3]; simple-icons notes GPL-2.0-or-later | one colour, 24×24 |
| [Godot Engine](https://github.com/godotengine/godot/blob/master/misc/logo/LICENSE.txt) | Andrea Calabró | [CC BY 4.0][by-4] | one colour, 24×24 |
| [GTK](https://commons.wikimedia.org/wiki/File:GTK_logo.svg) | Andreas Nilsson | [CC BY-SA 3.0][by-sa-3] | one colour, 24×24 |
| [Jenkins](https://www.jenkins.io/artwork/) | Frontside, for the [Jenkins project](https://jenkins.io/) | [CC BY-SA 3.0][by-sa-3] | one colour, 24×24 |
| [Neovim](https://neovim.io) | Jason Long | [CC BY 3.0][by-3]; simple-icons notes CC BY-SA 3.0 | one colour, 24×24 |
| [NixOS](https://github.com/NixOS/branding#logo-attribution) | Simon Frankau, Tim Cuthbertson and Daniel Baker, for the NixOS project | [CC BY 4.0][by-4] | 24×24, from the maker's one-colour file |
| [OpenTelemetry](https://github.com/cncf/artwork/tree/main/projects/opentelemetry) | not stated | [CC BY 4.0][by-4], noted by simple-icons; its maker's page names only the [trademark guidelines](https://www.linuxfoundation.org/trademark-usage/) | one colour, 24×24; text colour on a dark page |
| [PHP](https://www.php.net/download-logos.php) | Colin Viebrock | [CC BY-SA 4.0][by-sa-4] | one colour, 24×24 |
| [R](https://www.r-project.org/logo/) | © 2016 The R Foundation | [CC BY-SA 4.0][by-sa-4] | one colour, 24×24 |
| [Ruby](https://www.ruby-lang.org/en/about/logo/) | © 2006 Yukihiro Matsumoto | [CC BY-SA 2.5][by-sa-2] | one colour, 24×24 |
| [Rust](https://github.com/rust-lang/rust-artwork/tree/main/logo) | not stated; owned by the [Rust Foundation](https://rustfoundation.org/policy/rust-trademark-policy/) | [CC BY 4.0][by-4]; simple-icons notes CC BY-SA 4.0 | one colour, 24×24; text colour on a dark page |
| [Sass](https://sass-lang.com/styleguide/brand/) | not stated; page © the Sass team | [CC BY-NC-SA 3.0][by-nc-sa-3] | 24×24, in the one colour its maker gives |
| [Snapcraft](https://design.ubuntu.com/resources) | not stated | [CC BY-SA 3.0][by-sa-3], noted by simple-icons; its maker's page names no licence | one colour, 24×24 |
| [Solidity](https://docs.soliditylang.org/en/v0.8.6/brand-guide.html) | not stated; page © Ethereum | [CC BY 4.0][by-4] | one colour, 24×24; text colour on a dark page |
| [Tauri](https://github.com/tauri-apps/tauri#licenses) | Alve Larsson, Daniel Thompson-Yvetot and Guillaume Chau | [CC BY-NC-ND 4.0][by-nc-nd-4]; the version is noted by simple-icons alone | one colour, 24×24 |
| [Vivaldi](https://vivaldi.com/press/) | Vivaldi Technologies | [CC BY 4.0][by-4] | one colour, 24×24 |
| [Vue.js](https://github.com/vuejs/art#readme) | Evan You | [CC BY-NC-SA 4.0][by-nc-sa-4], with more conditions on its page | one colour, 24×24 |
| [Webpack](https://webpack.js.org/branding) | not stated; page © OpenJS Foundation and webpack contributors | no open licence; [trademark policy](https://trademark-policy.openjsf.org) of the OpenJS Foundation | one colour, 24×24 |
| [Yarn](https://github.com/yarnpkg/assets) | not stated | [CC BY 4.0][by-4] | one colour, 24×24 |
| [Zig](https://github.com/ziglang/logo) | not stated | [CC BY-SA 4.0][by-sa-4] | one colour, 24×24 |

Google asks for this line: The Android robot is reproduced or modified from work
created and shared by Google and used according to terms described in the
[Creative Commons 3.0 Attribution License][by-3].

When one of these marks leaves the file, take its row out too.

[by-3]: https://creativecommons.org/licenses/by/3.0/
[by-4]: https://creativecommons.org/licenses/by/4.0/
[by-sa-2]: https://creativecommons.org/licenses/by-sa/2.5/
[by-sa-3]: https://creativecommons.org/licenses/by-sa/3.0/
[by-sa-4]: https://creativecommons.org/licenses/by-sa/4.0/
[by-nc-4]: https://creativecommons.org/licenses/by-nc/4.0/
[by-nc-sa-3]: https://creativecommons.org/licenses/by-nc-sa/3.0/
[by-nc-sa-4]: https://creativecommons.org/licenses/by-nc-sa/4.0/
[by-nc-nd-4]: https://creativecommons.org/licenses/by-nc-nd/4.0/
[gpl-2]: https://www.gnu.org/licenses/old-licenses/gpl-2.0.html
[gpl-3]: https://www.gnu.org/licenses/gpl-3.0.html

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
