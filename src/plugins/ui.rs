use rhai::{Dynamic, Map};

#[derive(Debug, Clone)]
pub struct PluginButton {
    pub id: String,
    pub label: String,
    pub primary: bool,
}

#[derive(Debug, Clone)]
pub struct PluginDeviceCard {
    pub icon: String,
    pub name: String,
    pub status_text: String,
    pub value: String,
    pub progress: Option<f32>,
    pub tone: String,
    pub dimmed: bool,
}

#[derive(Debug, Clone)]
pub struct PluginFilterChip {
    pub id: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct PluginMatchCard {
    pub league: String,
    pub home_name: String,
    pub home_abbr: String,
    pub home_color: String,
    pub home_logo: String,
    pub home_score: String,
    pub away_name: String,
    pub away_abbr: String,
    pub away_color: String,
    pub away_logo: String,
    pub away_score: String,
    pub time_label: String,
    pub state: String,
    pub status_detail: String,
}

#[derive(Debug, Clone)]
pub enum PluginNode {
    Heading(String),
    Label { text: String, muted: bool },
    Metric { label: String, value: String },
    Progress(f32),
    GaugeRow {
        label: String,
        detail: String,
        value: String,
        progress: Option<f32>,
        tone: String,
    },
    DeviceCards(Vec<PluginDeviceCard>),
    MatchCards {
        filters: Vec<PluginFilterChip>,
        items: Vec<PluginMatchCard>,
        page_label: String,
        can_prev: bool,
        can_next: bool,
        empty_text: String,
    },
    Buttons(Vec<PluginButton>),
    PillBadge(String),
}

#[derive(Debug, Clone, Default)]
pub struct PluginRenderTree {
    pub nodes: Vec<PluginNode>,
    pub pill_badge: Option<String>,
}

pub fn parse_render_tree(val: Dynamic) -> PluginRenderTree {
    let mut tree = PluginRenderTree::default();
    let Ok(arr) = val.into_array() else {
        return tree;
    };

    for item in arr {
        let Ok(map) = item.try_cast::<Map>().ok_or(()) else {
            continue;
        };
        let kind = map
            .get("kind")
            .and_then(|v| v.clone().into_string().ok())
            .unwrap_or_default();

        match kind.as_str() {
            "heading" => {
                if let Some(t) = get_str(&map, "text") {
                    tree.nodes.push(PluginNode::Heading(t));
                }
            }
            "label" => {
                if let Some(t) = get_str(&map, "text") {
                    let muted = map
                        .get("muted")
                        .and_then(|v| v.as_bool().ok())
                        .unwrap_or(false);
                    tree.nodes.push(PluginNode::Label { text: t, muted });
                }
            }
            "metric" => {
                let label = get_str(&map, "label").unwrap_or_default();
                let value = get_str(&map, "value").unwrap_or_default();
                tree.nodes.push(PluginNode::Metric { label, value });
            }
            "progress" => {
                let v = map
                    .get("value")
                    .and_then(|v| v.as_float().ok().or_else(|| v.as_int().ok().map(|i| i as f64)))
                    .unwrap_or(0.0) as f32;
                tree.nodes.push(PluginNode::Progress(v.clamp(0.0, 1.0)));
            }
            "gauge_row" => {
                let label = get_str(&map, "label").unwrap_or_default();
                let detail = get_str(&map, "detail").unwrap_or_default();
                let value = get_str(&map, "value").unwrap_or_default();
                let tone = get_str(&map, "tone").unwrap_or_else(|| "accent".to_string());
                let progress = map.get("progress").and_then(|v| {
                    v.as_float()
                        .ok()
                        .or_else(|| v.as_int().ok().map(|i| i as f64))
                        .map(|f| (f as f32).clamp(0.0, 1.0))
                });
                tree.nodes.push(PluginNode::GaugeRow {
                    label,
                    detail,
                    value,
                    progress,
                    tone,
                });
            }
            "device_cards" => {
                if let Some(items) = map.get("items").and_then(|v| v.clone().into_array().ok()) {
                    let mut cards = Vec::new();
                    for item in items {
                        if let Some(cm) = item.try_cast::<Map>() {
                            let icon = get_str(&cm, "icon").unwrap_or_default();
                            let name = get_str(&cm, "name").unwrap_or_default();
                            let status_text = get_str(&cm, "status").unwrap_or_default();
                            let value = get_str(&cm, "value").unwrap_or_default();
                            let tone =
                                get_str(&cm, "tone").unwrap_or_else(|| "accent".to_string());
                            let dimmed = cm
                                .get("dimmed")
                                .and_then(|v| v.as_bool().ok())
                                .unwrap_or(false);
                            let progress = cm.get("progress").and_then(|v| {
                                v.as_float()
                                    .ok()
                                    .or_else(|| v.as_int().ok().map(|i| i as f64))
                                    .map(|f| (f as f32).clamp(0.0, 1.0))
                            });
                            cards.push(PluginDeviceCard {
                                icon,
                                name,
                                status_text,
                                value,
                                progress,
                                tone,
                                dimmed,
                            });
                        }
                    }
                    if !cards.is_empty() {
                        tree.nodes.push(PluginNode::DeviceCards(cards));
                    }
                }
            }
            "match_cards" => {
                let mut filters = Vec::new();
                if let Some(f_arr) = map.get("filters").and_then(|v| v.clone().into_array().ok()) {
                    for f in f_arr {
                        if let Some(fm) = f.try_cast::<Map>() {
                            let id = get_str(&fm, "id").unwrap_or_default();
                            let label = get_str(&fm, "label").unwrap_or_default();
                            let active = fm
                                .get("active")
                                .and_then(|v| v.as_bool().ok())
                                .unwrap_or(false);
                            if !id.is_empty() && !label.is_empty() {
                                filters.push(PluginFilterChip { id, label, active });
                            }
                        }
                    }
                }
                let mut items = Vec::new();
                if let Some(m_arr) = map.get("items").and_then(|v| v.clone().into_array().ok()) {
                    for m in m_arr {
                        if let Some(mm) = m.try_cast::<Map>() {
                            items.push(PluginMatchCard {
                                league: get_str(&mm, "league").unwrap_or_default(),
                                home_name: get_str(&mm, "home_name").unwrap_or_default(),
                                home_abbr: get_str(&mm, "home_abbr").unwrap_or_default(),
                                home_color: get_str(&mm, "home_color")
                                    .unwrap_or_else(|| "#3B82F6".to_string()),
                                home_logo: get_str(&mm, "home_logo").unwrap_or_default(),
                                home_score: get_str(&mm, "home_score").unwrap_or_default(),
                                away_name: get_str(&mm, "away_name").unwrap_or_default(),
                                away_abbr: get_str(&mm, "away_abbr").unwrap_or_default(),
                                away_color: get_str(&mm, "away_color")
                                    .unwrap_or_else(|| "#64748B".to_string()),
                                away_logo: get_str(&mm, "away_logo").unwrap_or_default(),
                                away_score: get_str(&mm, "away_score").unwrap_or_default(),
                                time_label: get_str(&mm, "time_label").unwrap_or_default(),
                                state: get_str(&mm, "state").unwrap_or_else(|| "pre".to_string()),
                                status_detail: get_str(&mm, "status_detail").unwrap_or_default(),
                            });
                        }
                    }
                }
                let page_label = get_str(&map, "page_label").unwrap_or_default();
                let can_prev = map
                    .get("can_prev")
                    .and_then(|v| v.as_bool().ok())
                    .unwrap_or(false);
                let can_next = map
                    .get("can_next")
                    .and_then(|v| v.as_bool().ok())
                    .unwrap_or(false);
                let empty_text = get_str(&map, "empty_text").unwrap_or_default();
                tree.nodes.push(PluginNode::MatchCards {
                    filters,
                    items,
                    page_label,
                    can_prev,
                    can_next,
                    empty_text,
                });
            }
            "buttons" => {
                if let Some(items) = map.get("items").and_then(|v| v.clone().into_array().ok()) {
                    let mut btns = Vec::new();
                    for b in items {
                        if let Some(bm) = b.try_cast::<Map>() {
                            let id = get_str(&bm, "id").unwrap_or_default();
                            let label = get_str(&bm, "label").unwrap_or_default();
                            let primary = bm
                                .get("primary")
                                .and_then(|v| v.as_bool().ok())
                                .unwrap_or(false);
                            if !id.is_empty() && !label.is_empty() {
                                btns.push(PluginButton { id, label, primary });
                            }
                        }
                    }
                    if !btns.is_empty() {
                        tree.nodes.push(PluginNode::Buttons(btns));
                    }
                }
            }
            "pill" => {
                if let Some(t) = get_str(&map, "text") {
                    if !t.is_empty() {
                        tree.pill_badge = Some(t.clone());
                        tree.nodes.push(PluginNode::PillBadge(t));
                    }
                }
            }
            _ => {}
        }
    }

    tree
}

fn get_str(map: &Map, key: &str) -> Option<String> {
    map.get(key).and_then(|v| v.clone().into_string().ok())
}
