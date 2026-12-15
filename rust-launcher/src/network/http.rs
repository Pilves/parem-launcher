//! HTTPS through the platform's HttpURLConnection, with the Kotlin app's
//! timeouts and byte limits. Every failure is the same "no reply".
use crate::{Obj, Result};
use jni::{JNIEnv, objects::JByteArray};

const CONNECT_TIMEOUT_MS: i32 = 10_000;

/// The fixed hosts Kotlin contacts. Wallpaper images come from hosts the
/// wallpaper list names and go through `fetch` directly.
const HOSTS: &[&str] = &[
    "api.open-meteo.com",
    "geocoding-api.open-meteo.com",
    "www.ecb.europa.eu",
    "pilves.github.io",
    "images.unsplash.com",
];

pub(crate) fn https(url: &str) -> bool {
    url.starts_with("https://")
}

/// The authority must be exactly one of the hosts: no port, no user info.
pub(crate) fn known_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    HOSTS.contains(&host)
}

/// The body of an HTTP 200 reply as a Java byte array, or None for anything
/// else: not HTTPS, a connect or read error, another status, or more than
/// `max_bytes`. No Java exception is left pending.
pub(crate) fn fetch<'j>(
    env: &mut JNIEnv<'j>,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
) -> Option<JByteArray<'j>> {
    if !https(url) {
        return None;
    }
    let mut connection = None;
    let body = read(env, url, max_bytes, read_timeout_ms, &mut connection);
    clear(env);
    if let Some(connection) = connection {
        let _ = env.call_method(&connection, "disconnect", "()V", &[]);
        clear(env);
    }
    body.ok().flatten()
}

/// Text replies are decoded leniently, as `String(bytes, UTF_8)` did.
pub(crate) fn text(
    env: &mut JNIEnv,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
) -> Option<String> {
    let bytes = fetch(env, url, max_bytes, read_timeout_ms)?;
    let bytes = env.convert_byte_array(&bytes).ok();
    clear(env);
    bytes.map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub(crate) fn clear(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

fn read<'j>(
    env: &mut JNIEnv<'j>,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
    slot: &mut Option<Obj<'j>>,
) -> Result<Option<JByteArray<'j>>> {
    let limit = i64::try_from(max_bytes).unwrap_or(i64::MAX);
    let address = env.new_string(url)?;
    let url = env.new_object(
        "java/net/URL",
        "(Ljava/lang/String;)V",
        &[(&address).into()],
    )?;
    let connection = env
        .call_method(&url, "openConnection", "()Ljava/net/URLConnection;", &[])?
        .l()?;
    if !env.is_instance_of(&connection, "java/net/HttpURLConnection")? {
        return Ok(None);
    }
    let connection = slot.insert(connection);
    env.call_method(
        &*connection,
        "setConnectTimeout",
        "(I)V",
        &[CONNECT_TIMEOUT_MS.into()],
    )?;
    env.call_method(
        &*connection,
        "setReadTimeout",
        "(I)V",
        &[read_timeout_ms.into()],
    )?;
    env.call_method(&*connection, "connect", "()V", &[])?;
    if env
        .call_method(&*connection, "getResponseCode", "()I", &[])?
        .i()?
        != 200
    {
        return Ok(None);
    }
    let input = env
        .call_method(
            &*connection,
            "getInputStream",
            "()Ljava/io/InputStream;",
            &[],
        )?
        .l()?;
    let out = env.new_object("java/io/ByteArrayOutputStream", "()V", &[])?;
    let chunk = env.new_byte_array(8192)?;
    let mut total = 0_i64;
    let complete = loop {
        let n = env
            .call_method(&input, "read", "([B)I", &[(&chunk).into()])?
            .i()?;
        if n < 0 {
            break true;
        }
        total += i64::from(n);
        if total > limit {
            break false;
        }
        env.call_method(
            &out,
            "write",
            "([BII)V",
            &[(&chunk).into(), 0.into(), n.into()],
        )?;
    };
    env.call_method(&input, "close", "()V", &[])?;
    if !complete {
        return Ok(None);
    }
    let bytes = env.call_method(&out, "toByteArray", "()[B", &[])?.l()?;
    Ok(Some(JByteArray::from(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_to_the_fixed_hosts() {
        assert!(known_host(
            "https://api.open-meteo.com/v1/forecast?latitude=1"
        ));
        assert!(known_host(
            "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml"
        ));
        assert!(known_host(
            "https://pilves.github.io/parem-launcher/wallpapers.json"
        ));
        assert!(!known_host("http://api.open-meteo.com/v1/forecast"));
        assert!(!known_host("https://api.open-meteo.com:444/v1"));
        assert!(!known_host("https://api.open-meteo.com@example.com/"));
        assert!(!known_host(
            "https://example.com/?https://api.open-meteo.com/"
        ));
        assert!(https("https://example.com/a.jpg"));
        assert!(!https("HTTP://example.com/a.jpg"));
    }
}
