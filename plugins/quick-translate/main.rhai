fn init(state) {
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "toggle_dir" {
        translate_toggle_dir();
    } else if action == "copy" {
        translate_copy();
    }
    state
}

fn render(state) {
    let snap = translate_status();
    [
        #{
            kind: "translate_panel",
            direction: snap["direction"],
            source_text: snap["source_text"],
            translated_text: snap["translated_text"],
            detected_lang: snap["detected_lang"],
            loading: snap["loading"],
            copied_flash: snap["copied_flash"],
            error: snap["error"]
        }
    ]
}
