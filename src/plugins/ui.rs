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
