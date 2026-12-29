# Tool logos

`src/lib/assets/logos/toolLogos.json` holds the marks neati shows beside tool
names (#579). It is one bundled file, loaded on first use. Nothing is fetched at
runtime, and no value from the Mac is ever rendered as artwork.

| Source | Version | Licence |
| --- | --- | --- |
| [simple-icons](https://github.com/simple-icons/simple-icons) | 16.42.0 | CC0-1.0 |
| [@lobehub/icons-static-svg](https://github.com/lobehub/lobe-icons) | 1.107.0 | MIT |
| [devicon](https://github.com/devicons/devicon) (Visual Studio Code) | 2.17.0 | MIT |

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

## Rules

- `ToolLogo` resolves a name through `src/lib/utils/toolLogos.ts`. A name without
  a mark gets its first letter on a stable colour of its own.
- A mark keeps its proportions and colour. One whose colour would vanish on the
  page uses the text colour instead.
- To add a mark, add its record to the JSON file with its source in this table,
  and an alias in `toolLogos.ts` when neati spells the name differently.
