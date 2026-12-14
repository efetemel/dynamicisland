fn init(state) {
    state["filter"] = "all";
    state["offset"] = 0;
    state
}

fn tick(state) {
    state
}

fn filter_quotes(quotes, f) {
    if f == "all" { return quotes; }
    let out = [];
    for q in quotes {
        if q["category"] == f {
            out.push(q);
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
    } else if action == "filter_fx" {
        state["filter"] = "fx";
        state["offset"] = 0;
    } else if action == "filter_crypto" {
        state["filter"] = "crypto";
        state["offset"] = 0;
    } else if action == "prev" {
        if off > 0 { state["offset"] = off - 1; }
    } else if action == "next" {
        let snap = markets_status();
        let filtered = filter_quotes(snap["quotes"], f);
        if off + 3 < filtered.len() { state["offset"] = off + 1; }
    } else if action == "refresh" {
        markets_refresh();
    }
    state
}

fn fmt_pct(v) {
    let scaled = (v * 100.0).to_int();
    let sign = if scaled >= 0 { "+" } else { "-" };
    let abs_v = if scaled < 0 { -scaled } else { scaled };
    let whole = abs_v / 100;
    let frac = abs_v % 100;
    let frac_s = if frac < 10 { `0${frac}` } else { `${frac}` };
    `${sign}${whole}.${frac_s}%`
}

fn render(state) {
    let snap = markets_status();
    let loading = snap["loading"];
    let err = snap["error"];
    let f = state["filter"];
    let filtered = filter_quotes(snap["quotes"], f);
    let total = filtered.len();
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
        let q = filtered[i];
        let chg = q["change_pct"];
        let sym = q["symbol"];
        let b_tone = if sym == "XAU" { "warn" } else if sym == "BTC" || sym == "ETH" { "accent" } else { "good" };
        cards.push(#{
            badge: sym,
            badge_tone: b_tone,
            title: q["name"],
            subtitle: "",
            value: q["price"],
            pill: fmt_pct(chg),
            pill_tone: if chg >= 0.0 { "good" } else { "danger" },
            action_id: ""
        });
        i += 1;
    }

    let page_label = "";
    if total > 0 {
        let s = off + 1;
        page_label = if s == end { `${s} / ${total}` } else { `${s}-${end} / ${total}` };
    }

    let empty_text = "Piyasa verisi yok.";
    if loading && total == 0 {
        empty_text = "Kurlar yükleniyor...";
    } else if err != "" && total == 0 {
        empty_text = "Piyasa verisi alınamadı.";
    }

    let filters = [
        #{ id: "filter_all", label: "Tümü", active: f == "all" },
        #{ id: "filter_fx", label: "Döviz & Altın", active: f == "fx" },
        #{ id: "filter_crypto", label: "Kripto", active: f == "crypto" }
    ];

    [
        #{
            kind: "list_cards",
            filters: filters,
            items: cards,
            page_label: page_label,
            can_prev: off > 0,
            can_next: off + visible < total,
            empty_text: empty_text
        }
    ]
}
