fn init(state) {
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "toggle_mic" {
        audio_toggle_mic();
    } else if action == "toggle_master" {
        audio_toggle_master();
    } else if action == "vol_up" {
        audio_step_volume(0.06);
    } else if action == "vol_down" {
        audio_step_volume(-0.06);
    } else if action.starts_with("out_") {
        let idx_str = action.sub_string(4);
        let idx = parse_int(idx_str);
        let snap = audio_status();
        let outs = snap["outputs"];
        if idx >= 0 && idx < outs.len() {
            let dev = outs[idx];
            audio_set_output(dev["id"]);
        }
    }
    state
}

fn render(state) {
    let snap = audio_status();
    let outs = snap["outputs"];
    let chips = [];
    let i = 0;
    while i < outs.len() {
        let o = outs[i];
        chips.push(#{
            id: `out_${i}`,
            label: o["name"],
            active: o["active"]
        });
        i += 1;
    }

    let nodes = [
        #{
            kind: "audio_panel",
            mic_available: snap["mic_available"],
            mic_muted: snap["mic_muted"],
            mic_name: snap["mic_name"],
            master_volume: snap["master_volume"],
            master_muted: snap["master_muted"],
            outputs: chips
        }
    ];

    if snap["mic_available"] && snap["mic_muted"] {
        nodes.push(#{ kind: "pill", text: "MİK KAPALI" });
    }

    nodes
}
