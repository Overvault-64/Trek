# Inline visualizations

## What it does

Lets an agent add a native visual artifact to an answer with a fenced `trek-viz` JSON block. Version 1 draws bars, lines, donuts, stats, tables, heatmaps, treemaps, timelines, flows, layers and bounded UI mockups, with Night or Paper theme tokens. A finished block always draws: what the schema refuses goes to a forgiving reader that repairs what is only presentation, draws what can be drawn, uses another picture when the asked-for one can't hold the data, then a table of the block's own keys and values, then its plain text. It never makes up, rounds, reorders or zero-fills a value, and what it leaves out it says in one quiet line under the picture ("2 rows had no value"). While a block is still being written it shows its frame and whole marks. Artifacts are inert: the format contains no HTML, CSS, URLs, scripts, filesystem access, or event handlers.

## Reach it as a user

Ask an agent to compare data visually, show a chart, or mock several interface treatments. The agent is told the supported schema automatically and should include the conclusion in prose. A valid artifact appears inline in its answer; use the copy button in the artifact header to copy its source JSON.

## Reach it with the CLI

```sh
./.agents/skills/verify-trek/scripts/trek-dev open draft
./.agents/skills/verify-trek/scripts/trek-dev send "mock:visualization"
./.agents/skills/verify-trek/scripts/trek-dev screenshot visualizations-night --output /tmp/trek-visualizations-night.png
./.agents/skills/verify-trek/scripts/trek-dev control theme paper
./.agents/skills/verify-trek/scripts/trek-dev screenshot visualizations-paper --output /tmp/trek-visualizations-paper.png
```

The mock response contains a labeled service-health heatmap and two side-by-side release-status treatments. It is deterministic and never invokes a real provider.

## Code

Schema and validation: `crates/trek-core/src/visualization.rs`; the forgiving reader is `visualization/lenient.rs` and `visualization/salvage.rs`. The web remote's twin is `site/remote/js/features/viz-read.js`, which the iPhone app runs too, from the copy in `ios/Trek/Resources/viz-read.js` (a test holds the two equal). All three read `crates/trek-core/fixtures/viz-broken.json` in their tests and must draw the same thing from each broken block in it: a change to one reader means a change to the other and to that file. Native GPUI rendering and Markdown block integration: `crates/trek-app/src/visualization/` (`mod.rs`, `charts.rs`, `diagrams.rs`, `layout.rs`, `mockup.rs`), `md.rs`, and `thread_view.rs`. Agent capability instructions start in `workspace.rs`; the deterministic path is `crates/trek-agents/src/mock.rs`.

## Verify

Both JSON fences render as native cards rather than code. The heatmap has weekday and service labels, each cell exposes its value, and the treatment cards keep their labels and values at narrow widths. Night and Paper both remain readable. Copying visualization data reports success. `logs --grep error` is empty. No finished block shows an error, a warning triangle or code: paste one with an empty column heading, a value missing, a donut with a negative part, or a bracket missing, and each draws a card, with a note only where something was left out.

Drawing every broken case and a spread of slips, narrow and wide: `cargo test -p trek-app --test visualization_broken` (`TREK_VIZ_EVERY=1` for every slip), `node --test script/site/test/viz-draw.test.mjs`, and `TrekTests/VizBrokenTests` on an iPhone simulator.
