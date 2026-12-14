fn init(state) {
    state["offset"] = 0;
    state
}

fn tick(state) {
    state
}

fn on_action(state, action) {
    let off = state["offset"];
    if action == "prev" {
        if off > 0 { state["offset"] = off - 1; }
    } else if action == "next" {
        let snap = steam_status();
        let total = snap["games"].len();
        if off + 3 < total { state["offset"] = off + 1; }
    }
    state
}

fn render(state) {
    let snap = steam_status();
    let installed = snap["installed"];
    let games = snap["games"];
    let total = games.len();
    let visible = 3;

    let off = state["offset"];
    let max_off = total - visible;
    if max_off < 0 { max_off = 0; }
    if off > max_off { off = max_off; }
    if off < 0 { off = 0; }

    let end = off + visible;
    if end > total { end = total; }

    let dl_pill = "";
    let cards = [];
    let i = off;
    while i < end {
        let g = games[i];
        let dl = g["downloading"];
        let p = g["progress"];
        let pct = (p * 100.0).to_int();
        if dl && dl_pill == "" {
            let short = g["name"];
            if short.len() > 10 { short = short.sub_string(0, 10); }
            dl_pill = `${short} %${pct}`;
        }
        cards.push(#{
            badge: if dl { "DL" } else { "ST" },
            badge_tone: if dl { "accent" } else { "muted" },
            title: g["name"],
            subtitle: g["detail"],
            value: if dl { `%${pct}` } else { "" },
            pill: if dl { "İniyor" } else { "" },
            pill_tone: if dl { "accent" } else { "muted" },
            progress: if dl { p } else { () },
            action_id: ""
        });
        i += 1;
    }

    let page_label = "";
    if total > 0 {
        let s = off + 1;
        page_label = if s == end { `${s} / ${total}` } else { `${s}-${end} / ${total}` };
    }

    let empty_text = if !installed {
        "Steam kurulumu bulunamadı."
    } else {
        "Kurulu Steam oyunu bulunamadı."
    };

    let nodes = [
        #{
            kind: "list_cards",
            filters: [],
            items: cards,
            page_label: page_label,
            can_prev: off > 0,
            can_next: off + visible < total,
            empty_text: empty_text
        }
    ];

    if dl_pill != "" {
        nodes.push(#{ kind: "pill", text: dl_pill });
    }

    nodes
}
