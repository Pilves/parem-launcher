//! Home shortcuts retain their activity and user, including inside folders.
use crate::{App, Result, Ui, home_rules, query};
use serde_json::{Value, json};

pub(super) const MAX_SLOTS: usize = 8;
pub(super) const FOLDER_LIMIT: usize = 4;
pub(super) const FOLDERS: &str = "FOLDER_DATA";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Link {
    pub name: String,
    pub package: String,
    pub activity: String,
    pub user: String,
    pub url: String,
}

impl Link {
    pub fn from_app(app: &App, name: String) -> Self {
        Self {
            name,
            package: app.package.clone(),
            activity: app.activity.clone(),
            user: app.user_string(),
            url: String::new(),
        }
    }

    pub fn from_prefs(ui: &Ui, prefix: &str) -> Self {
        Self {
            package: ui.string(&format!("{prefix}_PACKAGE")),
            activity: ui.string(&format!("{prefix}_CLASS_NAME")),
            user: ui.string(&format!("{prefix}_USER")),
            ..Default::default()
        }
    }

    fn from_json(data: &Value) -> Self {
        let field = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
        Self {
            name: field("appName"),
            package: field("packageName"),
            activity: field("activityClassName"),
            user: field("userString"),
            url: field("url"),
        }
    }

    fn as_json(&self) -> Value {
        let mut data = json!({"appName": self.name, "packageName": self.package,
            "activityClassName": self.activity, "userString": self.user});
        if !self.url.is_empty() {
            data["url"] = Value::String(self.url.clone());
        }
        data
    }

    pub fn present(&self) -> bool {
        !self.name.is_empty() || !self.package.is_empty() || !self.url.is_empty()
    }

    pub fn resolve(&self, ui: &Ui) -> Option<App> {
        ui.state
            .apps
            .iter()
            .find(|app| {
                !app.private
                    && app.package == self.package
                    && (if self.user.is_empty() {
                        app.user == ui.state.user
                    } else {
                        app.user_string() == self.user
                    })
                    && (self.activity.is_empty() || app.activity == self.activity)
            })
            .cloned()
    }

    pub fn launch(&self, ui: &mut Ui) -> Result {
        if !self.url.is_empty() {
            if let Some(url) = checked_url(ui, &self.url, false) {
                return ui.open_url(&url);
            }
            return super::message(ui, "unable_to_open_link");
        }
        // Never substitute the other profile's copy when one is unavailable.
        if let Some(app) = self.resolve(ui) {
            ui.launch(&app)
        } else {
            super::message(ui, "app_not_found")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Folder {
    pub name: String,
    pub links: Vec<Link>,
}

impl Folder {
    fn from_json(data: &Value) -> Option<Self> {
        Some(Self {
            name: data.get("name")?.as_str()?.to_owned(),
            links: data
                .get("apps")?
                .as_array()?
                .iter()
                .map(Link::from_json)
                .filter(Link::present)
                .take(FOLDER_LIMIT)
                .collect(),
        })
    }

    fn as_json(&self) -> Value {
        json!({"name": self.name, "apps": self.links.iter().take(FOLDER_LIMIT).map(Link::as_json).collect::<Vec<_>>()})
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Slot {
    pub link: Link,
    pub folder: Option<Folder>,
}

impl Slot {
    pub fn read(ui: &Ui, slot: usize) -> Self {
        let folders: Value = serde_json::from_str(&ui.string(FOLDERS)).unwrap_or_default();
        Self::from_store(ui, slot, &folders)
    }

    pub fn all(ui: &Ui) -> Vec<Self> {
        let folders: Value = serde_json::from_str(&ui.string(FOLDERS)).unwrap_or_default();
        (1..=count(ui))
            .map(|slot| Self::from_store(ui, slot, &folders))
            .collect()
    }

    fn from_store(ui: &Ui, slot: usize, folders: &Value) -> Self {
        let field = |name| ui.string(&format!("APP_{name}_{slot}"));
        Self {
            link: Link {
                name: field("NAME"),
                package: field("PACKAGE"),
                activity: field("ACTIVITY_CLASS_NAME"),
                user: field("USER"),
                url: field("URL"),
            },
            folder: Folder::from_json(&folders[slot.to_string()]),
        }
    }

    pub fn title(&self) -> &str {
        self.folder.as_ref().map_or(&self.link.name, |f| &f.name)
    }

    pub fn occupied(&self) -> bool {
        self.folder.is_some() || self.link.present()
    }

    pub fn save(&self, ui: &mut Ui, slot: usize) -> Result {
        if !(1..=MAX_SLOTS).contains(&slot) {
            return Ok(());
        }
        let mut folders: Value = serde_json::from_str(&ui.string(FOLDERS)).unwrap_or_default();
        if !folders.is_object() {
            folders = json!({});
        }
        let key = slot.to_string();
        if let Some(folder) = &self.folder {
            folders[key] = folder.as_json();
            ui.set_string(FOLDERS, &folders.to_string())?;
        } else if let Some(map) = folders.as_object_mut()
            && map.remove(&key).is_some()
        {
            ui.set_string(FOLDERS, &folders.to_string())?;
        }
        for (field, value) in [
            ("NAME", &self.link.name),
            ("PACKAGE", &self.link.package),
            ("ACTIVITY_CLASS_NAME", &self.link.activity),
            ("USER", &self.link.user),
            ("URL", &self.link.url),
        ] {
            ui.set_string(&format!("APP_{field}_{slot}"), value)?;
        }
        Ok(())
    }
}

pub(super) fn count(ui: &Ui) -> usize {
    ui.int("HOME_APPS_NUM", 4).clamp(0, MAX_SLOTS as i32) as usize
}

/// Bound labels to the Android text field's UTF-16 limit without cutting surrogate pairs.
pub(super) fn label(input: &str) -> String {
    let mut units = 0;
    input
        .trim()
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 40
        })
        .collect()
}

pub(super) fn visible(text: &str) -> bool {
    let points = text
        .chars()
        .filter(|c| {
            !c.is_control()
                && !c.is_whitespace()
                && !matches!(*c, '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .map(|c| c as i32)
        .collect::<Vec<_>>();
    home_rules::visible_label(&points)
}

pub(super) fn web_url(input: &str, new_input: bool) -> Option<String> {
    let input = input.trim();
    if input.is_empty()
        || input
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let digit = input
        .split_once(':')
        .is_some_and(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()));
    let url = match query::web_scheme(input, new_input, digit) {
        1 => {
            let (scheme, rest) = input.split_once("://")?;
            format!("{}://{rest}", scheme.to_ascii_lowercase())
        }
        2 => format!("https://{input}"),
        _ => return None,
    };
    let (scheme, _) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") || host(&url).is_empty() {
        return None;
    }
    Some(url)
}

pub(super) fn checked_url(ui: &mut Ui, input: &str, new_input: bool) -> Option<String> {
    let url = web_url(input, new_input)?;
    // java.net.URI enforces Android's authority and escape syntax, including
    // malformed percent encodings, on typed and previously stored values.
    let text = ui.js(&url).ok()?;
    if ui
        .env
        .new_object("java/net/URI", "(Ljava/lang/String;)V", &[(&text).into()])
        .is_err()
    {
        let _ = ui.env.exception_clear();
        return None;
    }
    Some(url)
}

pub(super) fn host(url: &str) -> &str {
    let authority = url
        .split_once("://")
        .map_or("", |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    if authority.starts_with('[') {
        return authority.split_inclusive(']').next().unwrap_or_default();
    }
    let name = authority.split(':').next().unwrap_or_default();
    name.strip_prefix("www.").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_preserve_profile_and_url_fields_and_limit_membership() {
        let mut folder = Folder {
            name: "Group".into(),
            links: vec![
                Link {
                    name: "Office".into(),
                    user: "UserHandle{10}".into(),
                    activity: "Main".into(),
                    package: "app".into(),
                    ..Link::default()
                },
                Link {
                    name: "Link".into(),
                    url: "https://example.org".into(),
                    ..Link::default()
                },
            ],
        };
        assert_eq!(Folder::from_json(&folder.as_json()), Some(folder.clone()));
        folder.links.extend(vec![folder.links[0].clone(); 4]);
        assert_eq!(Folder::from_json(&folder.as_json()).unwrap().links.len(), 4);
    }

    #[test]
    fn labels_and_websites_have_no_invisible_or_custom_scheme_shortcuts() {
        assert!(!visible("\u{00a0}\u{200b}\u{2060}\u{2800}"));
        assert!(visible("a\u{200d}"));
        assert_eq!(label(&format!("{}🚀", "x".repeat(39))), "x".repeat(39));
        assert_eq!(
            web_url("example.org", true).as_deref(),
            Some("https://example.org")
        );
        assert_eq!(
            web_url("HTTP://Example.org", true).as_deref(),
            Some("http://Example.org")
        );
        assert_eq!(host("https://www.example.org:8080/a#b"), "example.org");
        for bad in [
            "intent:foo",
            "javascript:void()",
            "https:///bad",
            "file:///x",
            "a b",
            "data:text/html,test",
        ] {
            assert_eq!(web_url(bad, true), None);
        }
    }
}
