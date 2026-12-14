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
        let snap = clipboard_status();
        let total = snap["items"].len();
        if off + 3 < total { state["offset"] = off + 1; }
    } else if action == "clear" {
        clipboard_clear();
        state["offset"] = 0;
    } else if action.starts_with("copy_") {
        let id = parse_int(action.sub_string(5));
        clipboard_copy(id);
    }
    state
}

fn render(state) {
    let snap = clipboard_status();
    let all = snap["items"];
    let copied_id = snap["copied_id"];
    let total = all.len();
    let visible = 3;

    let off = state["offset"];
    let max_off = total - visible;
    if max_off < 0 { max_off = 0; }
    if off > max_off { off = max_off; }
    if off < 0 { off = 0; }

    let end = off + visible;
    if end > total { end = total; }

    let cards = [];
    let i = off;
    while i < end {
        let e = all[i];
        let eid = e["id"];
        let is_copied = eid == copied_id;
        cards.push(#{
            badge: if e["pinned"] { "★" } else { `${i + 1}` },
            badge_tone: if is_copied { "good" } else if e["pinned"] { "warn" } else { "muted" },
            title: e["preview"],
            subtitle: "",
            value: if is_copied { "" } else { e["time_label"] },
            pill: if is_copied { "Kopyalandı" } else { "" },
            pill_tone: if is_copied { "good" } else { "muted" },
            action_id: `copy_${eid}`
        });
        i += 1;
    }

    let page_label = "";
    if total > 0 {
        let s = off + 1;
        page_label = if s == end { `${s} / ${total}` } else { `${s}-${end} / ${total}` };
    }

    let filters = [];
    if total > 0 {
        filters.push(#{ id: "clear", label: "Temizle", active: false });
    }

    [
        #{
            kind: "list_cards",
            filters: filters,
            items: cards,
            page_label: page_label,
            can_prev: off > 0,
            can_next: off + visible < total,
            empty_text: "Henüz kopyalanan metin yok."
        }
    ]
}
