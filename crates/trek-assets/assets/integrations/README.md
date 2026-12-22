# Integration logos

One tile per server in `trek_core::mcp_catalog`, named by its `id` (`linear.svg`,
`monday.png`), drawn by Settings › Connections and its integrations sheet. Each is a whole
tile with its own background, so it reads the same on every theme.

Where they come from:

- **thesvg** (most of them): the brand's own mark from [thesvg](https://github.com/glincker/thesvg)
  (thesvg.org), MIT, taken only where the icon's own licence there lets Trek pass the file on
  (CC0-1.0, MIT, Apache-2.0, BSD, ISC, Unlicense, CC-BY-4.0). The mark is set on a white tile,
  in its own colours; a brand that shows a white mark on its own colour is drawn so, and a
  one-colour mark thesvg keeps only in black is set in white on the brand's colour. Where the
  icon is a name beside a symbol too wide for a tile, the symbol is taken; where there is none,
  the server keeps the tile it had. `../../LOGOS.md` has each file's source icon, variant and
  licence, and each server left as it was, with the reason.
  `script/thesvg-logos.py` writes them (see `../logos/README.md`, "Regenerating").
- **Simple Icons**, for the tiles not replaced (an icon thesvg lists under a licence Trek can't
  pass on, or has no icon for): the mark from [Simple Icons](https://simpleicons.org) 16.39
  (CC0), on the brand colour Simple Icons records for it, in white or near-black by contrast.
- **The vendor's own icon** from its website or its official GitHub organisation's avatar, for
  the `.png` tiles and the few `.svg` ones (Apify, Context7, Customer.io, Exa, Granola, Jam,
  Manicule, Mux, Semgrep, Tavily) that neither of the others covers.
- **OpenRouter** (`openrouter.svg`): its app icon, the glyph from its
  [brand page](https://openrouter.ai/brand) in lime on near-black. Settings › Models draws the same
  glyph (`assets/logos/*/openrouter.png`). thesvg's OpenRouter icon is the earlier arrows logo,
  so it isn't used.
- **No tile**: a server whose maker publishes no mark under a licence Trek can use shows its
  initial (the sheet's fallback) rather than an invented logo.
- Google Cloud's own servers (Cloud Run, GKE, Cloud SQL, Cloud Logging, Firestore, BigQuery)
  each have the mark of their own product; the MCP project's reference servers (Memory, Time,
  Sequential Thinking) share the Model Context Protocol mark.

These logos are trademarks of their owners. Trek shows them only to identify the service a
server connects to (nominative use); no affiliation or endorsement is implied, and an owner
may ask for theirs to be removed or replaced at any time.
