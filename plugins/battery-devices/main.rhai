fn init(state) {
    state["data"] = peripherals_status();
    state
}

fn tick(state) {
    state["data"] = peripherals_status();
    state
}

fn on_action(state, action) {
    if action == "refresh" {
        peripherals_refresh();
        state["data"] = peripherals_status();
    }
    state
}

fn short_name(kind, fallback) {
    if kind == "mouse" { return "AJ159 Pro"; }
    if kind == "headset" { return "BlackShark V2"; }
    if kind == "keyboard" { return "Loyal Pro"; }
    fallback
}

fn render(state) {
    let data = state["data"];
    let enabled = data["enabled"];
    if !enabled {
        return [
            #{ kind: "heading", text: "Cihaz Pil Takibi Kapalı" },
            #{ kind: "label", text: "Ayarlar > Eklentiler bölümünden etkinleştirebilirsiniz.", muted: true }
        ];
    }

    let devices = data["devices"];
    if devices.len() == 0 {
        return [
            #{ kind: "heading", text: "Takip Edilen Cihaz Yok" },
            #{ kind: "label", text: "Ayarlar > Eklentiler bölümünden mouse, kulaklık veya klavye seçebilirsiniz.", muted: true }
        ];
    }
    let cards = [];
    let low_pill = "";

    for dev in devices {
        let kind = dev["kind"];
        let name = short_name(kind, dev["name"]);
        let status = dev["status"];
        let bat = dev["battery"];
        let charging = dev["charging"];
        let conn = dev["connection"];

        let status_text = "Bağlı değil";
        let value = "–";
        let tone = "muted";
        let dimmed = true;
        let progress = 0.0;

        if status == "online" {
            dimmed = false;
            if bat >= 0 {
                progress = bat.to_float() / 100.0;
                value = if charging { `%${bat} ⚡` } else { `%${bat}` };
                if charging {
                    tone = "good";
                    status_text = if conn != "" { `${conn} · Şarjda` } else { "Şarjda" };
                } else {
                    status_text = if conn != "" { conn } else { "Aktif" };
                    if bat > 35 {
                        tone = "good";
                    } else if bat >= 20 {
                        tone = "warn";
                    } else {
                        tone = "danger";
                        if low_pill == "" {
                            low_pill = `Pil %${bat}`;
                        }
                    }
                }
            } else if charging {
                progress = 1.0;
                value = "⚡";
                tone = "good";
                status_text = if conn != "" { `${conn} · Şarjda` } else { "Şarjda" };
            } else {
                status_text = if conn != "" { `${conn} · Bağlı` } else { "Bağlı" };
                value = "…";
                tone = "accent";
            }
        } else if status == "sleeping" {
            status_text = "Uykuda";
            if bat >= 0 {
                progress = bat.to_float() / 100.0;
                value = `%${bat}`;
            } else {
                value = "zZ";
            }
            tone = "muted";
            dimmed = true;
        } else if status == "driver_unavailable" {
            status_text = "Sürücü yok";
            value = "!";
            tone = "muted";
            dimmed = true;
        } else if status == "starting" {
            status_text = "Taranıyor";
            value = "…";
            tone = "muted";
            dimmed = true;
        }

        cards.push(#{
            icon: kind,
            name: name,
            status: status_text,
            value: value,
            progress: progress,
            tone: tone,
            dimmed: dimmed
        });
    }

    let nodes = [
        #{ kind: "device_cards", items: cards }
    ];

    if low_pill != "" {
        nodes.push(#{ kind: "pill", text: low_pill });
    }

    nodes
}
