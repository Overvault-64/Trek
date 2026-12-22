use super::*;

fn common(kind: &str, body: &str) -> String {
    format!(r#"{{"version":1,"title":"Demo","summary":"Useful summary","type":"{kind}",{body}}}"#)
}

#[test]
fn parses_every_visualization_variant() {
    let bar = parse(&common(
        "bar",
        r#""bars":[{"label":"Build","value":42,"tone":"positive"}],"y_label":"seconds","unit":"s""#,
    ))
    .unwrap();
    let VisualizationContent::Bar { unit, .. } = &bar.content else {
        panic!()
    };
    assert_eq!(unit.as_deref(), Some("s"));

    let heatmap = parse(&common(
        "heatmap",
        r#""x_labels":["Mon","Tue"],"y_labels":["API"],"values":[[2,4]]"#,
    ))
    .unwrap();
    assert!(matches!(
        heatmap.content,
        VisualizationContent::Heatmap { .. }
    ));

    let treemap = parse(&common(
        "treemap",
        r#""items":[{"label":"Core","weight":3},{"label":"UI","weight":2,"tone":"accent"}]"#,
    ))
    .unwrap();
    assert!(matches!(
        treemap.content,
        VisualizationContent::Treemap { .. }
    ));

    let mockup = parse(&common("mockup", r#""nodes":[{"kind":"card","text":"Status","children":[{"kind":"metric","text":"Passing","value":"98%","tone":"positive"}]}]"#)).unwrap();
    assert!(matches!(
        mockup.content,
        VisualizationContent::Mockup { .. }
    ));
}

#[test]
fn rejects_bad_shapes_values_and_fields() {
    assert!(
        parse(&common(
            "heatmap",
            r#""x_labels":["A","B"],"y_labels":["C"],"values":[[1]]"#
        ))
        .unwrap_err()
        .to_string()
        .contains("one value per x label")
    );
    assert!(
        parse(&common(
            "treemap",
            r#""items":[{"label":"none","weight":0}]"#
        ))
        .unwrap_err()
        .to_string()
        .contains("must be positive")
    );
    assert!(
        parse(&common(
            "bar",
            r#""bars":[{"label":"huge","value":1000000000000001}]"#
        ))
        .is_err()
    );
    assert!(
        parse(&common(
            "bar",
            r#""bars":[{"label":"x","value":1}],"script":"alert(1)""#
        ))
        .unwrap_err()
        .to_string()
        .contains("unknown field `script`")
    );
    assert!(
        parse(&common("scatter", r#""items":[]"#))
            .unwrap_err()
            .to_string()
            .contains("unsupported visualization type")
    );
}

#[test]
fn enforces_payload_text_count_and_depth_bounds() {
    let oversized = " ".repeat(MAX_PAYLOAD_BYTES + 1);
    assert!(matches!(
        parse(&oversized),
        Err(VisualizationError::PayloadTooLarge { .. })
    ));

    let long = "x".repeat(MAX_TEXT_CHARS + 1);
    let payload = format!(
        r#"{{"version":1,"title":"{long}","summary":"s","type":"bar","bars":[{{"label":"x","value":1}}]}}"#
    );
    assert!(
        parse(&payload)
            .unwrap_err()
            .to_string()
            .contains("maximum is 256")
    );

    let bars = (0..=MAX_MARKS)
        .map(|i| format!(r#"{{"label":"{i}","value":1}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(
        parse(&common("bar", &format!(r#""bars":[{bars}]"#)))
            .unwrap_err()
            .to_string()
            .contains("maximum is 128")
    );

    let mut node = r#"{"kind":"text","text":"leaf"}"#.to_string();
    for _ in 0..MAX_MOCK_DEPTH {
        node = format!(r#"{{"kind":"card","children":[{node}]}}"#);
    }
    assert!(
        parse(&common("mockup", &format!(r#""nodes":[{node}]"#)))
            .unwrap_err()
            .to_string()
            .contains("maximum mockup depth")
    );
}

#[test]
fn rejects_wrong_version() {
    let version = common("bar", r#""bars":[{"label":"x","value":1}]"#).replacen(
        "\"version\":1",
        "\"version\":2",
        1,
    );
    assert_eq!(
        parse(&version),
        Err(VisualizationError::UnsupportedVersion(2))
    );
}

fn err(kind: &str, body: &str) -> String {
    parse(&common(kind, body)).unwrap_err().to_string()
}

#[test]
fn the_minutes_timeline_a_user_hit_still_parses() {
    // Regression: this exact payload once read "invalid type: string \"minutes\"".
    let payload = r#"{"version":1,"title":"Where the minutes go","summary":"Build, CI, and release all pay the same two costs.","type":"timeline","events":[{"label":"Local dev build","start":0,"end":2,"lane":"Local"},{"label":"cargo test","start":2,"end":4,"lane":"Local"},{"label":"ci.yml macOS job","start":0,"end":40,"lane":"CI"},{"label":"ci.yml Windows job","start":0,"end":75,"lane":"CI"},{"label":"Release","start":0,"end":42,"lane":"Release"}],"ticks":"minutes"}"#;
    let viz = parse(payload).unwrap();
    let VisualizationContent::Timeline {
        events,
        ticks,
        unit,
    } = &viz.content
    else {
        panic!()
    };
    assert_eq!(unit.as_deref(), Some("minutes"));
    assert!(ticks.is_none());
    assert_eq!(events.len(), 5);
    let lanes: Vec<_> = events.iter().filter_map(|e| e.lane.as_deref()).collect();
    assert_eq!(lanes, ["Local", "Local", "CI", "CI", "Release"]);
}

#[test]
fn timeline_string_ticks_are_a_numeric_axis_unit() {
    // Regression: the real-world failure ended with `"ticks":"minutes"`.
    let payload = r#"{"version":1,"title":"Plan","summary":"Duration","type":"timeline","events":[{"label":"Build","start":0,"end":5},{"label":"Test","start":5,"end":12}],"ticks":"minutes"}"#;
    let viz = parse(payload).unwrap();
    let VisualizationContent::Timeline {
        events,
        ticks,
        unit,
    } = &viz.content
    else {
        panic!()
    };
    assert_eq!(unit.as_deref(), Some("minutes"));
    assert!(ticks.is_none());
    assert_eq!(events[1].end, Some(TimePoint::Number(12.)));
    assert_eq!(parse_partial(payload).drawable.as_ref(), Some(&viz));
}

#[test]
fn singleton_sequences_and_singular_keys_are_schema_aware() {
    for (kind, body) in [
        ("bar", r#""bar":{"label":"one","value":1}"#),
        ("timeline", r#""event":{"label":"one","start":1}"#),
        ("donut", r#""part":{"label":"one","value":1}"#),
        ("stats", r#""tile":{"label":"one","value":"1"}"#),
        ("treemap", r#""item":{"label":"one","weight":1}"#),
        ("layers", r#""layer":{"label":"one","item":"API"}"#),
        (
            "mockup",
            r#""node":{"kind":"card","child":{"kind":"text","text":"Hi"}}"#,
        ),
        ("table", r#""column":"A","row":[[1]]"#),
        ("flow", r#""node":{"id":"a","label":"A"}"#),
        (
            "line",
            r#""x_labels":["a","b"],"series":{"label":"A","value":[1,2]}"#,
        ),
    ] {
        assert!(parse(&common(kind, body)).is_ok(), "{kind}: {body}");
    }
    // A string sequence is a single label, not arbitrarily split on spaces or commas.
    let layers = parse(&common(
        "layers",
        r#""layers":[{"label":"L","items":"A, B"}]"#,
    ))
    .unwrap();
    let VisualizationContent::Layers { layers } = layers.content else {
        panic!()
    };
    assert_eq!(layers[0].items, ["A, B"]);
}

#[test]
fn text_arrays_join_and_numbers_become_text_only_in_text_fields() {
    let viz = parse(r#"{"version":"1","title":["Build","time"],"summary":42,"type":"stats","tiles":[{"label":2026,"value":12.5,"delta":["+1","today"]}]}"#).unwrap();
    assert_eq!(viz.title, "Build time");
    assert_eq!(viz.summary, "42");
    let VisualizationContent::Stats { tiles } = viz.content else {
        panic!()
    };
    assert_eq!(
        (
            &*tiles[0].label,
            &*tiles[0].value,
            tiles[0].delta.as_deref()
        ),
        ("2026", "12.5", Some("+1 today"))
    );
}

#[test]
fn numeric_strings_are_coerced_without_changing_ordinal_ticks_or_table_cells() {
    let bar = parse(&common("bar", r#""bars":[{"label":"A","value":"1.25e2"}]"#)).unwrap();
    let VisualizationContent::Bar { bars, .. } = bar.content else {
        panic!()
    };
    assert_eq!(bars[0].value, 125.);
    let line = parse(&common(
        "line",
        r#""x_labels":[1,2],"series":[{"label":"A","values":["1","2"]}]"#,
    ))
    .unwrap();
    let VisualizationContent::Line {
        x_labels, series, ..
    } = line.content
    else {
        panic!()
    };
    assert_eq!(x_labels, ["1", "2"]);
    assert_eq!(series[0].values, [Some(1.), Some(2.)]);
    let numeric = parse(&common(
        "timeline",
        r#""events":[{"label":"A","start":"0","end":"12.5"}],"ticks":"minutes""#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { events, .. } = numeric.content else {
        panic!()
    };
    assert_eq!(events[0].start, TimePoint::Number(0.));
    let ordinal = parse(&common(
        "timeline",
        r#""ticks":["2025","2026"],"events":[{"label":"A","start":"2025","end":2026}]"#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { events, .. } = ordinal.content else {
        panic!()
    };
    assert_eq!(events[0].start, TimePoint::Tick("2025".into()));
    assert_eq!(events[0].end, Some(TimePoint::Tick("2026".into())));
    let table = parse(&common("table", r#""columns":["ID"],"rows":[["001"]]"#)).unwrap();
    let VisualizationContent::Table { rows, .. } = table.content else {
        panic!()
    };
    assert_eq!(rows[0].cells(), [TableCell::Text("001".into())]);
}

#[test]
fn close_type_aliases_have_explicit_meanings() {
    for (alias, canonical) in TYPE_ALIASES {
        let body = match *canonical {
            "bar" => r#""bars":[{"label":"A","value":1}]"#,
            "line" => r#""x_labels":["a","b"],"series":[{"label":"A","values":[1,2]}]"#,
            "donut" => r#""parts":[{"label":"A","value":1}]"#,
            "stats" => r#""tiles":[{"label":"A","value":"1"}]"#,
            "heatmap" => r#""x_labels":["a"],"y_labels":["b"],"values":[[1]]"#,
            "treemap" => r#""items":[{"label":"A","weight":1}]"#,
            "timeline" => r#""events":[{"label":"A","start":1}]"#,
            "flow" => r#""nodes":[{"id":"a","label":"A"}]"#,
            "layers" => r#""layers":[{"label":"A"}]"#,
            "mockup" => r#""nodes":[{"kind":"divider"}]"#,
            "table" => r#""columns":["a"],"rows":[[1]]"#,
            _ => panic!(),
        };
        let viz = parse(&common(alias, body)).unwrap();
        assert_eq!(viz.content.kind(), *canonical, "{alias}");
        if *alias == "area" {
            assert!(matches!(
                viz.content,
                VisualizationContent::Line { area: true, .. }
            ));
        }
    }
    assert_eq!(
        parse(&common("Bar Chart", r#""bars":[{"label":"A","value":1}]"#))
            .unwrap()
            .content
            .kind(),
        "bar"
    );
}

#[test]
fn semantic_colour_spellings_are_tone_aliases_not_css() {
    let tone = |field: &str| {
        let body = format!(r#""bars":[{{"label":"A","value":1,{field}}}]"#);
        match parse(&common("bar", &body)).unwrap().content {
            VisualizationContent::Bar { bars, .. } => bars[0].tone,
            _ => panic!(),
        }
    };
    for field in [r#""color":"positive""#, r#""colour":"green""#] {
        assert_eq!(tone(field), Some(SemanticTone::Positive));
    }
    // How a mark looks is never the block's to say, so there's nothing missing either.
    for css in [
        r##""colour":"#f00""##,
        r##""tone":"#fff""##,
        r#""color":"url(x)""#,
    ] {
        assert_eq!(tone(css), None);
    }
    for (kind, body) in [
        (
            "mockup",
            r#""nodes":[{"kind":"badge","text":"OK","colour":"positive"}]"#,
        ),
        (
            "table",
            r#""columns":["a"],"rows":[{"cells":[1],"color":"info"}]"#,
        ),
    ] {
        assert!(parse(&common(kind, body)).is_ok());
    }
}

#[test]
fn missing_metadata_is_inferred_only_from_supplied_content() {
    let viz = parse(r#"{"title":"Plan","event":{"label":"A","start":0}}"#).unwrap();
    assert_eq!(viz.version, VERSION);
    assert_eq!(viz.summary, "Plan");
    assert_eq!(viz.content.kind(), "timeline");
    assert_eq!(
        parse(r#"{"summary":"Build","bars":[{"label":"A","value":1}]}"#)
            .unwrap()
            .title,
        "Build"
    );
    let flow = parse(&common("flow", r#""nodes":[{"id":"api"}]"#)).unwrap();
    let VisualizationContent::Flow { nodes, .. } = flow.content else {
        panic!()
    };
    assert_eq!(nodes[0].label, "api");
    assert!(
        parse(r#"{"bars":[{"label":"A","value":1}]}"#).is_err(),
        "no invented title"
    );
    for (body, kind) in [
        (r#"{"title":"A","nodes":[{"id":"api"}]}"#, "flow"),
        (
            r#"{"title":"A","nodes":[{"kind":"button","text":"Go"}]}"#,
            "mockup",
        ),
    ] {
        assert_eq!(parse(body).unwrap().content.kind(), kind);
    }
}

#[test]
fn ambiguous_coercions_and_conflicting_aliases_still_fail() {
    for (kind, body) in [
        (
            "timeline",
            r#""ticks":"minutes","events":[{"label":"A","start":"Monday"}]"#,
        ),
        (
            "timeline",
            r#""ticks":"minutes","unit":"hours","events":[{"label":"A","start":0}]"#,
        ),
        (
            "bar",
            r#""bar":[{"label":"A","value":1}],"bars":[{"label":"B","value":2}]"#,
        ),
        // "1,2,3" isn't grouped thousands; it stays a string and can't be a value.
        ("bar", r#""bars":[{"label":"A","value":"1,2,3"}]"#),
        ("bar", r#""bars":[{"label":"A","value":"NaN"}]"#),
    ] {
        assert!(parse(&common(kind, body)).is_err(), "{kind}: {body}");
    }
}

/// Slip cases as whole `common()` bodies: each has one reading and parses, or fails with a
/// reason that says what was wrong.
#[test]
fn realistic_model_slips_parse_or_fail_clearly() {
    let ok: &[(&str, &str)] = &[
        // Synonym and wrong-case keys; numbers dressed with units and commas.
        (
            "bar",
            r#""data":[{"name":"Build","value":"1,200"},{"x":"Test","y":"450"}]"#,
        ),
        ("bar", r#""Bars":[{"Label":"A","Value":"$3.2k"}]"#),
        (
            "donut",
            r#""slices":[{"name":"Rust","value":"62%"},{"name":"Other","value":38}],"units":"%""#,
        ),
        (
            "line",
            r#""labels":["Mon","Tue"],"data":{"label":"p95","values":["1,000","2.5k"]},"y_axis":"ms""#,
        ),
        (
            "stats",
            r#""metrics":[{"name":"Uptime","value":"99.9%","change":"+0.1","data":["1","2","3"]}]"#,
        ),
        ("stats", r#""kpis":{"label":"One","value":1}"#),
        (
            "table",
            r#""headers":["Service","p95"],"data":[["API","1,200"],{"cells":["DB",42],"color":"green"}]"#,
        ),
        (
            "table",
            r#""columns":["A"],"rows":[{"data":["x"],"tone":"red"}]"#,
        ),
        (
            "heatmap",
            r#""x_labels":["Mon","Tue"],"y_labels":["AM","PM"],"data":[["1","2"],["3","4"]]"#,
        ),
        // A matrix that runs one row per x label instead: transposed.
        (
            "heatmap",
            r#""x_labels":["Mon","Tue"],"y_labels":["AM","PM","Mid"],"values":[[1,2,3],[4,5,6]]"#,
        ),
        // A flat row-major list that exactly fills the grid.
        (
            "heatmap",
            r#""x_labels":["A","B"],"y_labels":["C","D"],"values":[1,2,3,4]"#,
        ),
        (
            "treemap",
            r#""data":[{"name":"Core","size":"2k"},{"label":"UI","value":3}]"#,
        ),
        // Date-string endpoints, no ticks: ordinal ticks, sorted into date order.
        (
            "timeline",
            r#""phases":[{"title":"Ship","from":"2026-08","to":"2026-11"},{"title":"Design","from":"2026-01","until":"2026-03"}]"#,
        ),
        (
            "timeline",
            r#""events":[{"label":"Ship","start":"Mar","end":"May","track":"Ops","tone":"green"}]"#,
        ),
        // Nulls in optional fields read as "not given".
        (
            "timeline",
            r#""events":[{"label":"Ship","start":1,"end":2,"lane":null,"tone":null}]"#,
        ),
        (
            "flow",
            r#""nodes":[{"id":"a","name":"API"},{"id":"b","label":"DB"}],"links":[{"source":"a","target":"b","text":"reads"}]"#,
        ),
        (
            "layers",
            r#""tiers":[{"name":"UI","contents":["Sidebar","Transcript"]},{"name":"Core"}]"#,
        ),
        // `type` for `kind`, nearest kinds, a boolean toggle, an inferred leaf.
        (
            "mockup",
            r#""nodes":[{"type":"panel","children":[{"kind":"Heading","text":"Hi"},{"kind":"switch","text":"On","value":true},{"kind":"spinner","text":"Load","value":"30%"}]}]"#,
        ),
        ("mockup", r#""nodes":[{"text":"a bare leaf"}]"#),
        ("mockup", r#""nodes":[{"kind":"frame","device":"iphone"}]"#),
    ];
    for (kind, body) in ok {
        assert!(
            parse(&common(kind, body)).is_ok(),
            "{kind}: {body} -> {:?}",
            parse(&common(kind, body)).unwrap_err()
        );
    }
    // Type aliases reach the same shapes.
    for (alias, body) in [
        ("pie", r#""parts":[{"label":"A","value":1}]"#),
        ("gantt", r#""events":[{"label":"A","start":0}]"#),
        ("kpi", r#""tiles":[{"label":"A","value":"1"}]"#),
        ("metrics", r#""tiles":[{"label":"A","value":"1"}]"#),
        ("diagram", r#""nodes":[{"id":"a","label":"A"}]"#),
        ("graph", r#""nodes":[{"id":"a","label":"A"}]"#),
        ("stack", r#""layers":[{"label":"A"}]"#),
    ] {
        let viz = parse(&common(alias, body)).unwrap();
        assert!(TYPES.contains(&viz.content.kind()), "{alias}");
    }
    // What must stay an error is still short and specific.
    let errors: &[(&str, &str, &str)] = &[
        // `data` on a flow could be its nodes or its edges.
        (
            "flow",
            r#""data":[{"id":"a","label":"A"}]"#,
            "unknown field `data`",
        ),
        // Two different readings of the same list.
        (
            "bar",
            r#""data":[{"label":"A","value":1}],"bars":[{"label":"A","value":2}]"#,
            "unknown field `data`",
        ),
        // A unit word on `ticks` can't be both a unit and a label when an endpoint isn't a
        // number.
        (
            "timeline",
            r#""ticks":"minutes","events":[{"label":"A","start":"Monday"}]"#,
            "expected a sequence",
        ),
        (
            "bar",
            r#""bars":[{"label":"A","value":1}],"footnote":"x""#,
            "unknown field `footnote`",
        ),
        // A number written as a list doesn't fit a value slot.
        (
            "bar",
            r#""bars":[{"label":"A","values":[1,2]}]"#,
            "unknown field `values`",
        ),
    ];
    for (kind, body, needle) in errors {
        let error = parse(&common(kind, body))
            .expect_err(&format!("{kind}: {body}"))
            .to_string();
        assert!(error.contains(needle), "{kind}: {body} -> {error}");
        assert!(error.len() < 160, "{kind}: {body} -> {error}");
    }
}

#[test]
fn date_string_endpoints_become_ordinal_ticks_in_order() {
    let viz = parse(&common(
        "timeline",
        r#""events":[{"label":"Build","start":"2026-04","end":"2026-08"},{"label":"Design","start":"2026-01","end":"2026-04"},{"label":"Ship","start":"2026-10"}]"#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { ticks, events, .. } = viz.content else {
        panic!()
    };
    let ticks = ticks.unwrap();
    assert_eq!(ticks, ["2026-01", "2026-04", "2026-08", "2026-10"]);
    assert_eq!(events[1].end, Some(TimePoint::Tick("2026-04".into())));
    // Months and quarters sort in their own order too; anything else keeps the
    // order the events arrived in.
    let viz = parse(&common(
        "timeline",
        r#""events":[{"label":"B","start":"March","end":"May"},{"label":"A","start":"January","end":"March"}]"#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { ticks, .. } = viz.content else {
        panic!()
    };
    assert_eq!(ticks.unwrap(), ["January", "March", "May"]);
    let viz = parse(&common(
        "timeline",
        r#""events":[{"label":"A","start":"alpha","end":"beta"},{"label":"B","start":"gamma"}]"#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { ticks, .. } = viz.content else {
        panic!()
    };
    assert_eq!(ticks.unwrap(), ["alpha", "beta", "gamma"]);
    // Into the next year: in the order it's written, not the calendar's.
    let viz = parse(&common(
        "timeline",
        r#""events":[{"label":"A","start":"Nov","end":"Feb"}]"#,
    ))
    .unwrap();
    let VisualizationContent::Timeline { ticks, .. } = viz.content else {
        panic!()
    };
    assert_eq!(ticks.unwrap(), ["Nov", "Feb"]);
}

#[test]
fn json5ish_noise_and_a_second_fence_are_stripped() {
    let body = r#"{
        // the build, by phase
        "version": 1,
        "title": "Build",
        "summary": "Where it went",
        "type": "bar",
        "bars": [
            {"label": "compile", "value": 3,},
            {"label": "link", "value": 1}, /* tail */
        ],
    }"#;
    let viz = parse(body).unwrap();
    let VisualizationContent::Bar { bars, .. } = viz.content else {
        panic!()
    };
    assert_eq!(bars.len(), 2);
    // A JSON fence inside the trek-viz fence.
    for fenced in [format!("```json\n{body}\n```"), format!("```json\n{body}")] {
        assert!(parse(&fenced).is_ok());
    }
    // A comment-looking token inside a string is text, not a comment.
    assert!(
        parse(&common(
            "bar",
            r#""bars":[{"label":"https://x","value":1}]"#
        ))
        .is_ok()
    );
}

#[test]
fn a_frames_device_may_be_said_as_its_value() {
    let drawn = read(
        r#"{"version":1,"title":"t","summary":"s","type":"mockup","nodes":[{"kind":"frame","value":"phone","children":[{"kind":"text","text":"Hello"}]}]}"#,
    );
    let VisualizationContent::Mockup { nodes } = &drawn.visualization.content else {
        panic!("a mockup");
    };
    assert_eq!(nodes[0].device, Some(MockDevice::Phone));
    // Read as the device, so it isn't drawn as words too.
    assert_eq!(nodes[0].children.len(), 1, "{nodes:?}");
    assert!(drawn.notes.is_empty(), "{:?}", drawn.notes);
}

#[test]
fn the_open_one_of_a_list_of_places_isnt_a_place_of_its_own() {
    let nav = |value: &str| {
        let drawn = read(&format!(
            r#"{{"version":1,"title":"t","summary":"s","type":"mockup","nodes":[{{"kind":"nav","value":"{value}","children":[{{"kind":"text","text":"General"}},{{"kind":"text","text":"Appearance"}}]}}]}}"#
        ));
        let VisualizationContent::Mockup { nodes } = drawn.visualization.content else {
            panic!("a mockup");
        };
        nodes.into_iter().next().unwrap()
    };
    let open = nav("appearance");
    assert_eq!(open.value.as_deref(), Some("Appearance"));
    assert_eq!(open.children.len(), 2, "{open:?}");
    // One that names none of them is still words to show.
    let words = nav("Settings");
    assert_eq!(words.value, None);
    assert_eq!(words.children[0].text.as_deref(), Some("Settings"));
}

#[test]
fn instructions_stay_compact_and_cover_every_type() {
    assert!(
        AGENT_INSTRUCTIONS.chars().count() < 1_750,
        "{} chars",
        AGENT_INSTRUCTIONS.chars().count()
    );
    for kind in TYPES {
        assert!(
            AGENT_INSTRUCTIONS.contains(&format!("{kind} `"))
                || AGENT_INSTRUCTIONS.contains(&format!("{kind} ")),
            "{kind}"
        );
    }
    for kind in [
        "input", "toggle", "progress", "avatar", "image", "list", "tabs", "nav", "frame", "phone",
        "browser", "window", "tablet",
    ] {
        assert!(AGENT_INSTRUCTIONS.contains(kind), "{kind}");
    }
    // Math renders too, with all four delimiters.
    for delim in ["`$…$`", "`$$…$$`", r"`\(…\)`", r"`\[…\]`"] {
        assert!(AGENT_INSTRUCTIONS.contains(delim), "{delim}");
    }
}

#[test]
fn every_type_has_a_wire_name_and_known_fields() {
    let bodies = [
        ("bar", r#""bars":[{"label":"a","value":1}]"#),
        (
            "line",
            r#""x_labels":["a","b"],"series":[{"label":"s","values":[1,2]}]"#,
        ),
        ("donut", r#""parts":[{"label":"a","value":1}]"#),
        ("stats", r#""tiles":[{"label":"a","value":"1"}]"#),
        ("table", r#""columns":["a"],"rows":[["x"]]"#),
        (
            "heatmap",
            r#""x_labels":["a"],"y_labels":["b"],"values":[[1]]"#,
        ),
        ("treemap", r#""items":[{"label":"a","weight":1}]"#),
        ("timeline", r#""events":[{"label":"a","start":1}]"#),
        ("flow", r#""nodes":[{"id":"a","label":"A"}]"#),
        ("layers", r#""layers":[{"label":"a"}]"#),
        ("mockup", r#""nodes":[{"kind":"divider"}]"#),
    ];
    assert_eq!(bodies.len(), TYPES.len());
    for ((kind, body), listed) in bodies.iter().zip(TYPES) {
        assert_eq!(kind, listed);
        let viz = parse(&common(kind, body)).unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert_eq!(viz.content.kind(), *kind);
        // What a renderer copies parses back to the same thing.
        assert_eq!(parse(&serde_json::to_string(&viz).unwrap()).unwrap(), viz);
        assert!(
            err(kind, &format!(r#"{body},"html":"<b>""#)).contains("unknown field `html`"),
            "{kind}"
        );
    }
}

#[test]
fn line_charts_line_up_with_their_axis() {
    let viz = parse(&common(
        "line",
        r#""x_labels":["Mon","Tue","Wed"],"series":[{"label":"p50","values":[1,2,3],"tone":"info"},{"label":"p95","values":[4,5,6]}],"area":true,"y_label":"latency","unit":"ms""#,
    ))
    .unwrap();
    let VisualizationContent::Line {
        series, area, unit, ..
    } = viz.content
    else {
        panic!()
    };
    assert_eq!((series.len(), area, unit.as_deref()), (2, true, Some("ms")));
    assert!(
        err(
            "line",
            r#""x_labels":["a"],"series":[{"label":"s","values":[1]}]"#
        )
        .contains("at least two x labels")
    );
    assert!(
        err(
            "line",
            r#""x_labels":["a","b"],"series":[{"label":"s","values":[1]}]"#
        )
        .contains("one value per x label")
    );
    assert!(err("line", r#""x_labels":["a","b"],"series":[]"#).contains("1 to 6 series"));
    let seven = (0..7)
        .map(|i| format!(r#"{{"label":"{i}","values":[1,2]}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(
        err(
            "line",
            &format!(r#""x_labels":["a","b"],"series":[{seven}]"#)
        )
        .contains("1 to 6 series")
    );
    assert!(err("line", r#""x_labels":["a","b"],"series":[{"label":"s","values":[1,2]}],"unit":"this unit is far too long to sit beside a number on an axis""#).contains("maximum is 48"));
}

#[test]
fn donuts_and_stats_stay_small() {
    assert!(parse(&common("donut", r#""parts":[{"label":"Rust","value":62,"tone":"accent"},{"label":"Other","value":38}],"unit":"%""#)).is_ok());
    assert!(err("donut", r#""parts":[{"label":"none","value":0}]"#).contains("above 0"));
    assert!(err("donut", r#""parts":[]"#).contains("1 to 12 parts"));
    let many = (0..13)
        .map(|i| format!(r#"{{"label":"{i}","value":1}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(err("donut", &format!(r#""parts":[{many}]"#)).contains("1 to 12 parts"));

    let viz = parse(&common("stats", r#""tiles":[{"label":"Success","value":"99.94%","delta":"+0.2 pts","trend":[1,2,3],"tone":"positive"}]"#)).unwrap();
    let VisualizationContent::Stats { tiles } = viz.content else {
        panic!()
    };
    assert_eq!(tiles[0].trend.as_deref(), Some(&[1., 2., 3.][..]));
    assert!(
        err(
            "stats",
            r#""tiles":[{"label":"a","value":"1","trend":[1]}]"#
        )
        .contains("2 to 256 values")
    );
    let numeric = parse(&common("stats", r#""tiles":[{"label":"a","value":1}]"#)).unwrap();
    let VisualizationContent::Stats { tiles } = numeric.content else {
        panic!()
    };
    assert_eq!(
        tiles[0].value, "1",
        "unformatted numeric values become strings"
    );
    assert!(
        err(
            "stats",
            &format!(r#""tiles":[{{"label":"a","value":"{}"}}]"#, "9".repeat(49))
        )
        .contains("maximum is 48")
    );
    assert!(err("stats", r#""tiles":[]"#).contains("1 to 24 tiles"));
}

#[test]
fn tables_mix_text_and_numbers_in_rectangular_rows() {
    let viz = parse(&common("table", r#""columns":["Service","p95"],"rows":[["API",120.5],{"cells":["Workers",940],"tone":"warning"}]"#)).unwrap();
    let VisualizationContent::Table { rows, .. } = viz.content else {
        panic!()
    };
    assert_eq!(
        rows[0].cells(),
        &[TableCell::Text("API".into()), TableCell::Number(120.5)]
    );
    assert_eq!(rows[1].tone(), Some(SemanticTone::Warning));
    assert!(err("table", r#""columns":["a","b"],"rows":[["x"]]"#).contains("one cell per column"));
    assert!(err("table", r#""columns":["a"],"rows":[]"#).contains("1 to 100 rows"));
    for body in [
        r#""columns":["a"],"rows":[[true]]"#,
        // A blank corner, as a comparison has.
        r#""columns":["","Free"],"rows":[["Price",0]]"#,
    ] {
        assert!(parse(&common("table", body)).is_ok(), "{body}");
    }
    assert!(
        err(
            "table",
            r#""columns":["a"],"rows":[{"cells":["x"],"href":"y"}]"#
        )
        .contains("invalid")
    );
    let columns = (0..12)
        .map(|i| format!(r#""c{i}""#))
        .collect::<Vec<_>>()
        .join(",");
    let row = format!(
        "[{}]",
        (0..12).map(|i| i.to_string()).collect::<Vec<_>>().join(",")
    );
    let rows = vec![row; 84].join(",");
    assert!(
        err(
            "table",
            &format!(r#""columns":[{columns}],"rows":[{rows}]"#)
        )
        .contains("more than 1000 cells")
    );
}

#[test]
fn timelines_take_numbers_or_their_own_ticks() {
    assert!(parse(&common("timeline", r#""events":[{"label":"Design","start":0,"end":2,"lane":"UI"},{"label":"Ship","start":4}],"unit":"wk""#)).is_ok());
    assert!(parse(&common("timeline", r#""ticks":["Oct","Nov","Dec"],"events":[{"label":"Beta","start":"Oct","end":"Nov","tone":"info"},{"label":"GA","start":"Dec"}]"#)).is_ok());
    assert!(
        err("timeline", r#""events":[{"label":"x","start":3,"end":1}]"#)
            .contains("ends before it starts")
    );
    assert!(
        err(
            "timeline",
            r#""ticks":["Oct","Nov"],"events":[{"label":"x","start":"Nov","end":"Oct"}]"#
        )
        .contains("ends before it starts")
    );
    assert!(
        err(
            "timeline",
            r#""ticks":["Beta"],"events":[{"label":"x","start":"GA"}]"#
        )
        .contains("not one of the ticks")
    );
    assert!(
        err(
            "timeline",
            r#""ticks":["Oct"],"events":[{"label":"x","start":1}]"#
        )
        .contains("must name a tick")
    );
    assert!(err("timeline", r#""events":[]"#).contains("1 to 64 events"));
    let lanes = (0..25)
        .map(|i| format!(r#"{{"label":"e","start":1,"lane":"l{i}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(err("timeline", &format!(r#""events":[{lanes}]"#)).contains("more than 24 lanes"));
}

#[test]
fn flows_reference_only_their_own_nodes() {
    let viz = parse(&common("flow", r#""nodes":[{"id":"ui","label":"Composer","group":"App"},{"id":"core","label":"Workspace","detail":"routes turns","tone":"accent"}],"edges":[{"from":"ui","to":"core","label":"send"}]"#)).unwrap();
    let VisualizationContent::Flow { nodes, edges } = viz.content else {
        panic!()
    };
    assert_eq!((nodes.len(), edges.len()), (2, 1));
    assert!(parse(&common("flow", r#""nodes":[{"id":"a","label":"A"},{"id":"b","label":"B"}],"edges":[{"from":"a","to":"b"},{"from":"b","to":"a"}]"#)).is_ok(), "cycles are drawn, not refused");
    assert!(
        err(
            "flow",
            r#""nodes":[{"id":"a","label":"A"},{"id":"a","label":"B"}]"#
        )
        .contains("not unique")
    );
    assert!(
        err(
            "flow",
            r#""nodes":[{"id":"a","label":"A"}],"edges":[{"from":"a","to":"a"}]"#
        )
        .contains("to itself")
    );
    // A box named only by its arrow, an id nobody sees, the same arrow twice: one reading each.
    for body in [
        r#""nodes":[{"id":"a","label":"A"}],"edges":[{"from":"a","to":"ghost"}]"#,
        r#""nodes":[{"id":"a b","label":"A"}]"#,
        r#""nodes":[{"id":"a","label":"A"},{"id":"b","label":"B"}],"edges":[{"from":"a","to":"b"},{"from":"a","to":"b"}]"#,
    ] {
        assert!(parse(&common("flow", body)).is_ok(), "{body}");
    }
    assert!(err("flow", r#""nodes":[]"#).contains("1 to 40 nodes"));
    let nodes = (0..41)
        .map(|i| format!(r#"{{"id":"n{i}","label":"N"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(err("flow", &format!(r#""nodes":[{nodes}]"#)).contains("1 to 40 nodes"));
    let nodes = (0..10)
        .map(|i| format!(r#"{{"id":"n{i}","label":"N"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let edges = (0..10)
        .flat_map(|a| {
            (0..10)
                .filter(move |b| *b != a)
                .map(move |b| format!(r#"{{"from":"n{a}","to":"n{b}"}}"#))
        })
        .take(81)
        .collect::<Vec<_>>()
        .join(",");
    assert!(
        err("flow", &format!(r#""nodes":[{nodes}],"edges":[{edges}]"#))
            .contains("more than 80 edges")
    );
}

#[test]
fn layers_are_a_short_stack_of_short_items() {
    assert!(parse(&common("layers", r#""layers":[{"label":"UI","detail":"GPUI views","items":["Sidebar","Transcript"],"tone":"accent"},{"label":"Core"}]"#)).is_ok());
    assert!(err("layers", r#""layers":[]"#).contains("1 to 12 layers"));
    let items = (0..17)
        .map(|i| format!(r#""i{i}""#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(
        err(
            "layers",
            &format!(r#""layers":[{{"label":"x","items":[{items}]}}]"#)
        )
        .contains("more than 16 items")
    );
}

#[test]
fn mockup_v2_kinds_and_device_frames() {
    let tree = r#""nodes":[{"kind":"frame","device":"phone","text":"Release","children":[
        {"kind":"nav","text":"Trek","children":[{"kind":"avatar","text":"Ada Lovelace"}]},
        {"kind":"tabs","value":"Health","children":[{"kind":"text","text":"Health"},{"kind":"text","text":"Deploys"}]},
        {"kind":"input","text":"Search services","value":"workers"},
        {"kind":"toggle","text":"Auto-rollback","value":"on"},
        {"kind":"progress","text":"Rollout","value":"64%","tone":"info"},
        {"kind":"image","text":"Latency chart","value":"wide"},
        {"kind":"list","children":[{"kind":"text","text":"API"},{"kind":"text","text":"Workers"}]}]}]"#;
    let viz = parse(&common("mockup", &tree.replace('\n', ""))).unwrap();
    let VisualizationContent::Mockup { nodes } = viz.content else {
        panic!()
    };
    assert_eq!(nodes[0].device, Some(MockDevice::Phone));
    for device in ["browser", "window", "tablet"] {
        assert!(
            parse(&common(
                "mockup",
                &format!(r#""nodes":[{{"kind":"frame","device":"{device}"}}]"#)
            ))
            .is_ok()
        );
    }
    let bad = [
        (
            r#"{"kind":"tabs","value":"Z","children":[{"kind":"text","text":"A"}]}"#,
            "name one of its tabs",
        ),
        (r#"{"kind":"tabs"}"#, "1 to 12 text children"),
        (
            r#"{"kind":"toggle","text":"x","value":"maybe"}"#,
            "`on` or `off`",
        ),
        (r#"{"kind":"progress","value":"140%"}"#, "0 to 100"),
        (r#"{"kind":"progress"}"#, "0 to 100"),
        (
            r#"{"kind":"image","value":"https://example.com/a.png"}"#,
            "must be one of",
        ),
        (
            r#"{"kind":"avatar","text":"A","value":"x"}"#,
            "cannot have a value",
        ),
        (r#"{"kind":"image","src":"x"}"#, "unknown field `src`"),
    ];
    for (node, message) in bad {
        let e = err("mockup", &format!(r#""nodes":[{node}]"#));
        assert!(e.contains(message), "{node}: {e}");
    }
    assert_eq!(progress_fraction(" 64 % "), Some(0.64));
}

#[test]
fn a_block_still_arriving_draws_its_whole_marks() {
    let full = common(
        "bar",
        r#""bars":[{"label":"a","value":12},{"label":"b","value":128},{"label":"c \"q\"","value":7}],"x_label":"s""#,
    );
    let at = |needle: &str| &full[..full.find(needle).unwrap() + needle.len()];
    // Nothing yet but the type and title: something to frame, nothing to draw.
    let early = parse_partial(at(r#""type":"bar""#));
    assert_eq!(
        (
            early.kind.as_deref(),
            early.title.as_deref(),
            early.drawable.is_none()
        ),
        (Some("bar"), Some("Demo"), true)
    );
    assert!(
        parse_partial(r#"{"version":1,"title":"De"#).title.is_none(),
        "only a title written in full"
    );
    // A number still arriving is left out, not drawn as 12 on its way to 128.
    let mid = parse_partial(at(r#""value":12"#));
    assert!(mid.drawable.is_none(), "{mid:?}");
    let one = parse_partial(at(r#""value":12},{"label":"b","value":12"#));
    let VisualizationContent::Bar { bars, .. } = one.drawable.unwrap().content else {
        panic!()
    };
    assert_eq!(bars.iter().map(|b| b.value).collect::<Vec<_>>(), vec![12.0]);
    let two = parse_partial(at(r#"{"label":"c \"q"#));
    let VisualizationContent::Bar { bars, .. } = two.drawable.unwrap().content else {
        panic!()
    };
    assert_eq!(bars.len(), 2);
    // Closed, with the fence still to come; and every prefix reads without a panic.
    let done = parse_partial(&format!("{full}\n``"));
    assert!(done.complete && done.drawable == parse(&full).ok());
    for end in 0..=full.len() {
        let _ = parse_partial(&full[..end]);
    }
    // A row of a table only once it's whole; a line's series only once it has every value.
    // (`common` closes the object; a block still arriving hasn't.)
    let open = |kind: &str, body: &str| common(kind, body).strip_suffix('}').unwrap().to_string();
    let table = open("table", r#""columns":["a","b"],"rows":[["x",1],["y","#);
    let VisualizationContent::Table { rows, .. } = parse_partial(&table).drawable.unwrap().content
    else {
        panic!()
    };
    assert_eq!(rows.len(), 1);
    let line = open(
        "line",
        r#""x_labels":["a","b"],"series":[{"label":"s","values":[1,2]},{"label":"t","values":[3"#,
    );
    let VisualizationContent::Line { series, .. } = parse_partial(&line).drawable.unwrap().content
    else {
        panic!()
    };
    assert_eq!(series.len(), 1);
}
