fn init(state) {
    state["running"] = false;
    state["mode"] = "focus"; // "focus" or "break"
    state["total"] = 25 * 60;
    state["remaining"] = 25 * 60;
    state
}

fn tick(state) {
    if state["running"] {
        let rem = state["remaining"] - 1;
        if rem <= 0 {
            if state["mode"] == "focus" {
                state["mode"] = "break";
                state["total"] = 5 * 60;
                state["remaining"] = 5 * 60;
            } else {
                state["mode"] = "focus";
                state["total"] = 25 * 60;
                state["remaining"] = 25 * 60;
            }
            state["running"] = false;
        } else {
            state["remaining"] = rem;
        }
    }
    state
}

fn on_action(state, action) {
    if action == "toggle" {
        state["running"] = !state["running"];
    } else if action == "reset" {
        state["running"] = false;
        state["remaining"] = state["total"];
    } else if action == "switch" {
        state["running"] = false;
        if state["mode"] == "focus" {
            state["mode"] = "break";
            state["total"] = 5 * 60;
            state["remaining"] = 5 * 60;
        } else {
            state["mode"] = "focus";
            state["total"] = 25 * 60;
            state["remaining"] = 25 * 60;
        }
    }
    state
}

fn render(state) {
    let rem = state["remaining"];
    let total = state["total"];
    let progress = 1.0 - (rem.to_float() / total.to_float());
    let mode_label = if state["mode"] == "focus" { "Odaklanma (25 dk)" } else { "Kısa Mola (5 dk)" };
    let toggle_label = if state["running"] { "Duraklat" } else { "Başlat" };
    let switch_label = if state["mode"] == "focus" { "Molaya Geç" } else { "Odağa Geç" };

    let nodes = [
        #{ kind: "metric", label: mode_label, value: fmt_mmss(rem) },
        #{ kind: "progress", value: progress },
        #{
            kind: "buttons",
            items: [
                #{ id: "toggle", label: toggle_label, primary: true },
                #{ id: "reset", label: "Sıfırla", primary: false },
                #{ id: "switch", label: switch_label, primary: false }
            ]
        }
    ];

    if state["running"] {
        nodes.push(#{ kind: "pill", text: fmt_mmss(rem) });
    }

    nodes
}
