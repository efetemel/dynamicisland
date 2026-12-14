fn init(state) {
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "target_cf" {
        ping_set_target("cf");
    } else if action == "target_google" {
        ping_set_target("google");
    } else if action == "target_valve" {
        ping_set_target("valve");
    } else if action == "toggle_run" {
        ping_toggle();
    }
    state
}

fn render(state) {
    let snap = ping_status();
    let tid = snap["target_id"];
    let cur = snap["current_ms"];
    let avg = snap["avg_ms"];
    let jit = snap["jitter_ms"];
    let loss = snap["loss_pct"];
    let running = snap["running"];

    let cur_text = "…";
    let tone = "muted";
    if !running {
        cur_text = "Durdu";
        tone = "muted";
    } else if cur >= 0 {
        cur_text = `${cur} ms`;
        if cur <= 45 {
            tone = "good";
        } else if cur <= 85 {
            tone = "warn";
        } else {
            tone = "danger";
        }
    }

    let loss_int = loss.to_int();
    let targets = [
        #{ id: "target_cf", label: "1.1.1.1", active: tid == "cf" },
        #{ id: "target_google", label: "8.8.8.8", active: tid == "google" },
        #{ id: "target_valve", label: "Valve EU", active: tid == "valve" }
    ];

    [
        #{
            kind: "ping_panel",
            targets: targets,
            running: running,
            current_text: cur_text,
            tone: tone,
            avg_text: `Ort ${avg} ms`,
            jitter_text: `Jitter ${jit} ms`,
            loss_text: `Kayıp %${loss_int}`,
            history: snap["history"]
        }
    ]
}
