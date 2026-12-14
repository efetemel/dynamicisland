fn init(state) {
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "mode_cd" {
        timer_set_mode(false);
    } else if action == "mode_sw" {
        timer_set_mode(true);
    } else if action == "preset_5" {
        timer_preset(5);
    } else if action == "preset_15" {
        timer_preset(15);
    } else if action == "preset_25" {
        timer_preset(25);
    } else if action == "preset_45" {
        timer_preset(45);
    } else if action == "add_1" {
        timer_add_min();
    } else if action == "toggle" {
        timer_toggle();
    } else if action == "reset" {
        timer_reset();
    } else if action == "lap" {
        timer_lap();
    }
    state
}

fn render(state) {
    let snap = timer_status();
    let nodes = [
        #{
            kind: "timer_panel",
            is_stopwatch: snap["is_stopwatch"],
            running: snap["running"],
            display_text: snap["display_text"],
            progress: snap["progress"],
            preset_mins: snap["preset_mins"],
            lap_text: snap["lap_text"],
            finished: snap["finished"]
        }
    ];
    if snap["running"] {
        nodes.push(#{ kind: "pill", text: snap["display_text"] });
    }
    nodes
}
