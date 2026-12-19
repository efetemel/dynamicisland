use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct MarketQuote {
    pub id: String,
    pub category: String, // "fx" | "crypto"
    pub symbol: String,
    pub name: String,
    pub price_text: String,
    pub change_pct: f64,
}

#[derive(Debug, Clone)]
pub struct MarketsSnapshot {
    pub loading: bool,
    pub error: Option<String>,
    pub quotes: Vec<MarketQuote>,
}

impl Default for MarketsSnapshot {
    fn default() -> Self {
        Self {
            loading: true,
            error: None,
            quotes: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct MarketsHandle {
    state: Arc<Mutex<MarketsSnapshot>>,
    wake: Arc<(Mutex<bool>, Condvar)>,
}

impl MarketsHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(MarketsSnapshot::default()));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));

        let state_bg = state.clone();
        let wake_bg = wake.clone();

        std::thread::Builder::new()
            .name("markets-worker".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(6))
                    .timeout_read(Duration::from_secs(10))
                    .user_agent(concat!("DynamicIsland/", env!("CARGO_PKG_VERSION")))
                    .build();

                loop {
                    let res = fetch_markets(&agent);
                    let changed = {
                        let mut s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                        let was_loading = s.loading;
                        s.loading = false;
                        match res {
                            Ok(q) => {
                                let diff = was_loading
                                    || s.error.is_some()
                                    || s.quotes.len() != q.len()
                                    || s.quotes.iter().zip(q.iter()).any(|(a, b)| {
                                        a.price_text != b.price_text
                                            || (a.change_pct - b.change_pct).abs() > 0.01
                                    });
                                s.quotes = q;
                                s.error = None;
                                diff
                            }
                            Err(e) => {
                                if s.quotes.is_empty() && s.error.as_deref() != Some(e.as_str()) {
                                    s.error = Some(e);
                                    true
                                } else {
                                    was_loading
                                }
                            }
                        }
                    };
                    if changed {
                        if let Some(ref cb) = notify_redraw {
                            cb();
                        }
                    }

                    let (lock, cvar) = &*wake_bg;
                    let mut triggered = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if !*triggered {
                        let (guard, _) = cvar
                            .wait_timeout(triggered, Duration::from_secs(180))
                            .unwrap_or_else(|e| e.into_inner());
                        triggered = guard;
                    }
                    *triggered = false;
                }
            })
            .ok();

        Self { state, wake }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        Self {
            state: Arc::new(Mutex::new(MarketsSnapshot {
                loading: false,
                error: None,
                quotes: vec![MarketQuote {
                    id: "usd".into(),
                    category: "fx".into(),
                    symbol: "USD".into(),
                    name: "Amerikan Doları".into(),
                    price_text: "₺36.42".into(),
                    change_pct: 0.18,
                }],
            })),
            wake: Arc::new((Mutex::new(false), Condvar::new())),
        }
    }

    pub fn snapshot(&self) -> MarketsSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn request_refresh(&self) {
        let (lock, cvar) = &*self.wake;
        let mut t = lock.lock().unwrap();
        *t = true;
        cvar.notify_one();
    }
}

fn fetch_markets(agent: &ureq::Agent) -> Result<Vec<MarketQuote>, String> {
    let url = "https://api.binance.com/api/v3/ticker/24hr?symbols=%5B%22USDTTRY%22,%22EURUSDT%22,%22PAXGUSDT%22,%22BTCUSDT%22,%22ETHUSDT%22%5D";
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Bağlantı hatası: {}", e))?;
    let json: Value = resp
        .into_json()
        .map_err(|e| format!("JSON hatası: {}", e))?;
    parse_binance_tickers(&json)
}

pub fn parse_binance_tickers(json: &Value) -> Result<Vec<MarketQuote>, String> {
    let arr = json.as_array().ok_or_else(|| "Geçersiz veri".to_string())?;
    let mut map: HashMap<String, (f64, f64)> = HashMap::new();
    for item in arr {
        let sym = item
            .get("symbol")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let price = item
            .get("lastPrice")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let pct = item
            .get("priceChangePercent")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        if !sym.is_empty() && price > 0.0 {
            map.insert(sym.to_string(), (price, pct));
        }
    }

    let mut out = Vec::new();
    let usd_try = map.get("USDTTRY").copied();

    if let Some((p, pct)) = usd_try {
        out.push(MarketQuote {
            id: "usd".into(),
            category: "fx".into(),
            symbol: "USD".into(),
            name: "Dolar / TL".into(),
            price_text: format!("₺{:.2}", p),
            change_pct: pct,
        });
    }
    if let (Some((eur_u, eur_pct)), Some((u_try, u_pct))) = (map.get("EURUSDT"), usd_try) {
        out.push(MarketQuote {
            id: "eur".into(),
            category: "fx".into(),
            symbol: "EUR".into(),
            name: "Euro / TL".into(),
            price_text: format!("₺{:.2}", eur_u * u_try),
            change_pct: eur_pct + u_pct,
        });
    }
    if let (Some((paxg, p_pct)), Some((u_try, u_pct))) = (map.get("PAXGUSDT"), usd_try) {
        let gram_try = (paxg / 31.1034768) * u_try;
        out.push(MarketQuote {
            id: "gold".into(),
            category: "fx".into(),
            symbol: "XAU".into(),
            name: "Gram Altın".into(),
            price_text: format!("₺{:.0}", gram_try),
            change_pct: p_pct + u_pct,
        });
    }
    if let Some((btc, pct)) = map.get("BTCUSDT").copied() {
        out.push(MarketQuote {
            id: "btc".into(),
            category: "crypto".into(),
            symbol: "BTC".into(),
            name: "Bitcoin".into(),
            price_text: format!("${:.0}", btc),
            change_pct: pct,
        });
    }
    if let Some((eth, pct)) = map.get("ETHUSDT").copied() {
        out.push(MarketQuote {
            id: "eth".into(),
            category: "crypto".into(),
            symbol: "ETH".into(),
            name: "Ethereum".into(),
            price_text: format!("${:.0}", eth),
            change_pct: pct,
        });
    }

    if out.is_empty() {
        return Err("Piyasa verisi boş".to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_binance_tickers_computes_try_and_gold() {
        let sample = json!([
            { "symbol": "USDTTRY", "lastPrice": "36.00", "priceChangePercent": "0.10" },
            { "symbol": "EURUSDT", "lastPrice": "1.08", "priceChangePercent": "0.20" },
            { "symbol": "PAXGUSDT", "lastPrice": "2650.00", "priceChangePercent": "0.50" },
            { "symbol": "BTCUSDT", "lastPrice": "95000.0", "priceChangePercent": "2.40" },
            { "symbol": "ETHUSDT", "lastPrice": "3400.0", "priceChangePercent": "-1.10" }
        ]);
        let quotes = parse_binance_tickers(&sample).unwrap();
        assert_eq!(quotes.len(), 5);
        assert_eq!(quotes[0].symbol, "USD");
        assert_eq!(quotes[0].price_text, "₺36.00");
        assert_eq!(quotes[2].symbol, "XAU");
        assert!(quotes[2].price_text.starts_with('₺'));
        assert_eq!(quotes[3].symbol, "BTC");
    }
}
