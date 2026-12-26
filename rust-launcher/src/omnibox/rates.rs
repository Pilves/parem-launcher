//! Download the same fixed ECB feed for every conversion, never the query.
//! Keep old rates on a network or parsing error.
use crate::{Page, Result, Ui, network, now_ms, query};
use std::collections::BTreeMap;

const FEED: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
const CACHE: &str = "CURRENCY_RATES";
const SUCCESS: &str = "CURRENCY_LAST_SUCCESS_MS";
const ATTEMPT: &str = "CURRENCY_LAST_ATTEMPT_MS";

#[derive(Default)]
pub(crate) struct Rates {
    pub date: String,
    per_euro: BTreeMap<String, f64>,
    tried: bool,
    pub busy: bool,
}

impl Rates {
    fn cached(text: &str) -> Self {
        Self {
            tried: true,
            ..Self::parse(text, false).unwrap_or_default()
        }
    }

    fn parse(text: &str, xml: bool) -> Option<Self> {
        let raw: Vec<u16> = text.encode_utf16().collect();
        let fields = query::rates(&raw, xml, true, true);
        let token = |pos: &[i32]| String::from_utf16_lossy(&raw[pos[0] as usize..pos[1] as usize]);
        let date = token(fields.get(..2)?);
        let mut per_euro = BTreeMap::new();
        for row in fields[2..].chunks_exact(4) {
            if let Ok(value) = token(&row[2..]).parse::<f64>()
                && value.is_finite()
                && value > 0.
            {
                per_euro.insert(token(row), value);
            }
        }
        (!per_euro.is_empty()).then_some(Self {
            date,
            per_euro,
            ..Self::default()
        })
    }

    fn encode(&self) -> String {
        use std::fmt::Write;
        let mut text = format!("{}|", self.date);
        for (i, (key, value)) in self.per_euro.iter().enumerate() {
            let separator = if i == 0 { "" } else { ";" };
            let _ = write!(text, "{separator}{key}={value}");
        }
        text
    }

    pub(super) fn rate(&self, code: &str) -> Option<f64> {
        if code == "EUR" {
            Some(1.0)
        } else {
            self.per_euro.get(code).copied()
        }
    }
}

/// Saved rates can wait ten minutes for the next try. Without any, a
/// conversion shows nothing until a download works, so try again sooner.
fn due(now: i64, success: i64, attempt: i64, saved: bool) -> bool {
    let retry = if saved { 600_000 } else { 30_000 };
    !(0..86_400_000).contains(&now.wrapping_sub(success))
        && !(0..retry).contains(&now.wrapping_sub(attempt))
}

pub(super) fn ensure(ui: &mut Ui) -> Result {
    let rates = &ui.state.drawer.rates;
    if rates.busy || (rates.tried && !rates.date.is_empty()) {
        return Ok(());
    }
    // Saved rates load once per drawer, on the first conversion. A fresh cache
    // or a throttled retry still needs to show the saved quote immediately.
    let rates = Rates::cached(&ui.string(CACHE));
    let saved = !rates.date.is_empty();
    ui.state.drawer.rates = rates;
    let now = now_ms();
    if !due(now, ui.long(SUCCESS, 0), ui.long(ATTEMPT, 0), saved) {
        return Ok(());
    }
    ui.set_long(ATTEMPT, now)?;
    ui.state.drawer.rates.busy = true;
    // A successful fixed-feed download should still refresh the cache if
    // the user has left the drawer by the time the network replies.
    ui.persistent(|ui| {
        ui.background_work(
            |env, _| {
                let data = match network::get(env, FEED, 256 * 1024) {
                    Ok(text) => Rates::parse(&text, true),
                    Err(_) => {
                        env.exception_clear()?;
                        None
                    }
                };
                Ok(data)
            },
            move |ui, data| {
                if ui.long(ATTEMPT, 0) != now {
                    return Ok(());
                }
                if let Some(mut updated) = data {
                    ui.set_string(CACHE, &updated.encode())?;
                    ui.set_long(SUCCESS, now)?;
                    if ui.state.page == Page::Drawer {
                        updated.tried = true;
                        ui.state.drawer.rates = updated;
                    }
                } else {
                    // Count from the failure, or a slow one would be due
                    // again as soon as the result is redrawn below.
                    ui.set_long(ATTEMPT, now_ms())?;
                }
                if ui.state.page == Page::Drawer {
                    ui.state.drawer.rates.busy = false;
                    ui.screen(crate::drawer::rerun)?;
                }
                Ok(())
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_conversion_uses_saved_rates_even_when_no_download_is_due() {
        let rates = Rates::cached("2026-01-02|USD=1.20;GBP=0.90");
        assert_eq!(rates.date, "2026-01-02");
        assert_eq!(rates.rate("USD"), Some(1.20));
        assert!(rates.tried && !rates.busy);
        let missing = Rates::cached("invalid");
        assert!(missing.tried && missing.date.is_empty());
        assert!(!Rates::default().tried);
    }

    #[test]
    fn the_bundled_root_serves_only_the_feed_host() {
        let config = include_str!("../../res/xml/network_security_config.xml");
        let host = FEED.split('/').nth(2).unwrap();
        assert_eq!(config.matches("<domain ").count(), 1);
        assert!(config.contains(&format!(
            r#"<domain includeSubdomains="false">{host}</domain>"#
        )));
        assert!(config.contains(r#"src="system""#));
        for wider in [
            "<base-config",
            r#"includeSubdomains="true""#,
            "cleartextTraffic",
        ] {
            assert!(!config.contains(wider), "{wider}");
        }
    }

    #[test]
    fn rates_and_retry_windows() {
        let feed = "<Cube time='2026-01-02'><Cube currency='USD' rate='1.20'/><Cube currency='JPY' rate='0'/></Cube>";
        let rates = Rates::parse(feed, true).unwrap();
        let loaded = Rates::parse(&rates.encode(), false).unwrap();
        assert_eq!(loaded.rate("EUR"), Some(1.));
        assert_eq!(loaded.rate("USD"), Some(1.20));
        assert_eq!(loaded.rate("JPY"), None);
        assert!(Rates::parse("<Cube time='2026-01-02'/>", true).is_none());
        assert!(!due(100_000_000, 20_000_000, 0, true));
        assert!(!due(100_000_000, 0, 99_999_999, true));
        assert!(due(100_000_000, 0, 99_400_000, true));
        assert!(due(100, 300, 200, true));
        // Without saved rates only the last half minute holds a retry back.
        assert!(!due(100_000_000, 0, 99_970_001, false));
        assert!(due(100_000_000, 0, 99_970_000, false));
        assert!(!due(100_000_000, 0, 99_970_000, true));
    }
}
