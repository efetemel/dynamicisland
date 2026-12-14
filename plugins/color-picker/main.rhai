fn init(state) {
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "copy_hex" {
        colorpicker_copy_hex();
    } else if action == "copy_rgb" {
        colorpicker_copy_rgb();
    } else if action.starts_with("hist_") {
        let idx = parse_int(action.sub_string(5));
        colorpicker_select(idx);
    }
    state
}

fn render(state) {
    let snap = colorpicker_status();
    [
        #{
            kind: "color_picker_panel",
            has_color: snap["has_color"],
            hex: snap["hex"],
            rgb_css: snap["rgb_css"],
            copied_label: snap["copied_label"],
            history: snap["history"]
        }
    ]
}
