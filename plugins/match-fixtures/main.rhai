fn init(state) {
    state["filter"] = "all";
    state["offset"] = 0;
    state
}

fn tick(state) {
    state
}

fn filter_matches(all_matches, filter) {
    if filter == "all" {
        return all_matches;
    }
    let out = [];
    for m in all_matches {
        if m["league_id"] == filter {
            out.push(m);
        }
    }
    out
}

fn on_action(state, action) {
    let f = state["filter"];
    let off = state["offset"];

    if action == "filter_all" {
        state["filter"] = "all";
        state["offset"] = 0;
    } else if action == "filter_sl" {
        state["filter"] = "sl";
        state["offset"] = 0;
    } else if action == "filter_ucl" {
        state["filter"] = "ucl";
        state["offset"] = 0;
    } else if action == "filter_uel" {
        state["filter"] = "uel";
        state["offset"] = 0;
    } else if action == "prev" {
        let next_off = off - 1;
        if next_off < 0 {
            next_off = 0;
        }
        state["offset"] = next_off;
    } else if action == "next" {
        let snap = fixtures_status();
        let filtered = filter_matches(snap["matches"], f);
        let total = filtered.len();
        if off + 3 < total {
            state["offset"] = off + 1;
        }
    } else if action == "refresh" {
        fixtures_refresh();
    }

    state
}

fn render(state) {
    let snap = fixtures_status();
    let loading = snap["loading"];
    let err = snap["error"];
    let all_matches = snap["matches"];
    let f = state["filter"];
    let off = state["offset"];

    let filtered = filter_matches(all_matches, f);
    let total = filtered.len();
    let visible = 3;

    let max_off = total - visible;
    if max_off < 0 {
        max_off = 0;
    }
    if off > max_off {
        off = max_off;
    }
    if off < 0 {
        off = 0;
    }

    let items = [];
    let end = off + visible;
    if end > total {
        end = total;
    }
    let i = off;
    while i < end {
        items.push(filtered[i]);
        i += 1;
    }

    let page_label = "";
    if total > 0 {
        let start_disp = off + 1;
        if start_disp == end {
            page_label = `${start_disp} / ${total}`;
        } else {
            page_label = `${start_disp}-${end} / ${total}`;
        }
    }

    let empty_text = "Önümüzdeki 7 günde maç bulunamadı.";
    if loading && total == 0 {
        empty_text = "Fikstür yükleniyor...";
    } else if err != "" && total == 0 {
        empty_text = "Fikstür alınamadı. Yenile'yi deneyin.";
    } else if total == 0 && f != "all" {
        empty_text = "Bu ligde 7 gün içinde maç yok.";
    }

    let filters = [
        #{ id: "filter_all", label: "Tümü", active: f == "all" },
        #{ id: "filter_sl", label: "Süper Lig", active: f == "sl" },
        #{ id: "filter_ucl", label: "UCL", active: f == "ucl" },
        #{ id: "filter_uel", label: "UEL", active: f == "uel" },
    ];

    [
        #{
            kind: "match_cards",
            filters: filters,
            items: items,
            page_label: page_label,
            can_prev: off > 0,
            can_next: off + visible < total,
            empty_text: empty_text,
        }
    ]
}
