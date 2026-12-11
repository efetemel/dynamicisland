fn init(state) {
    state["count"] = 0;
    state["goal"] = 8;
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    if action == "inc" {
        state["count"] = state["count"] + 1;
    } else if action == "dec" {
        if state["count"] > 0 {
            state["count"] = state["count"] - 1;
        }
    } else if action == "reset" {
        state["count"] = 0;
    }
    state
}

fn render(state) {
    let count = state["count"];
    let goal = state["goal"];
    let progress = count.to_float() / goal.to_float();
    [
        #{ kind: "metric", label: "Günlük Hedef", value: `${count} / ${goal}` },
        #{ kind: "progress", value: progress },
        #{
            kind: "buttons",
            items: [
                #{ id: "inc", label: "+1 Artır", primary: true },
                #{ id: "dec", label: "-1 Azalt", primary: false },
                #{ id: "reset", label: "Sıfırla", primary: false }
            ]
        }
    ]
}
