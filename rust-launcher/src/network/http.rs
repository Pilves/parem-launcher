//! HTTPS through the platform's HttpURLConnection, with the Kotlin app's
//! timeouts and byte limits. Every failure is the same "no reply".
use crate::{Obj, Result};
use jni::{JNIEnv, objects::JByteArray};

const CONNECT_TIMEOUT_MS: i32 = 10_000;
// Bound how much a single successful read can return between cancellation checks.
const MAX_CHUNK: i32 = 64 * 1024;

/// The fixed hosts Parem contacts. Wallpaper images go through `fetch`
/// directly, from the image hosts below.
const HOSTS: &[&str] = &[
    "api.open-meteo.com",
    "geocoding-api.open-meteo.com",
    "www.ecb.europa.eu",
    "pilves.github.io",
    "images.unsplash.com",
];

/// The hosts `web/wallpapers.json` uses. A list entry elsewhere gets the
/// fixed image, so a changed list cannot add a host without a release.
const IMAGE_HOSTS: &[&str] = &["images.unsplash.com", "images.pexels.com"];

pub(crate) fn https(url: &str) -> bool {
    url.starts_with("https://")
}

/// The authority must be exactly one of the hosts: no port, no user info.
fn on(hosts: &[&str], url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    hosts.contains(&host)
}

pub(crate) fn known_host(url: &str) -> bool {
    on(HOSTS, url)
}

pub(crate) fn image_host(url: &str) -> bool {
    on(IMAGE_HOSTS, url)
}

/// The byte array and the length of its valid prefix for an HTTP 200 reply.
/// No Java exception is left pending on failure.
pub(crate) fn fetch<'j>(
    env: &mut JNIEnv<'j>,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
    active: &impl Fn() -> bool,
) -> Option<(JByteArray<'j>, i32)> {
    if !https(url) || !active() {
        return None;
    }
    let mut connection = None;
    let body = read(
        env,
        url,
        max_bytes,
        read_timeout_ms,
        &mut connection,
        active,
    );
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
    text_while(env, url, max_bytes, read_timeout_ms, &|| true)
}

pub(super) fn text_while(
    env: &mut JNIEnv,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
    active: &impl Fn() -> bool,
) -> Option<String> {
    let (bytes, len) = fetch(env, url, max_bytes, read_timeout_ms, active)?;
    let bytes = env.auto_local(bytes);
    let bytes = env.convert_byte_array(&bytes).ok();
    clear(env);
    bytes.map(|b| decode_text(b, len as usize))
}

fn decode_text(mut bytes: Vec<u8>, len: usize) -> String {
    bytes.truncate(len);
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

pub(crate) fn clear(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

/// The extra byte lets an exactly full response reach EOF without a resize.
/// Content-Length is only a hint, particularly after transparent decompression.
struct Bounds {
    size: i32,
    capacity: i32,
    limit: i32,
}

impl Bounds {
    fn new(max_bytes: usize, length: i32) -> Self {
        let limit = max_bytes.min((i32::MAX - 1) as usize) as i32;
        // A server claiming a large body must send some data before we grow.
        let initial = if (1..=limit).contains(&length) {
            length.min(1024 * 1024)
        } else {
            8192.min(limit)
        };
        Self {
            size: 0,
            capacity: initial + 1,
            limit,
        }
    }

    fn next_read(&self, active: bool) -> Option<i32> {
        active.then_some((self.capacity - self.size).min(MAX_CHUNK))
    }

    fn append(&mut self, n: i32) -> bool {
        if n <= 0 || n > self.capacity - self.size || n > self.limit - self.size {
            return false;
        }
        self.size += n;
        if self.size == self.capacity {
            self.capacity = self.size.saturating_mul(2).min(self.limit) + 1;
        }
        true
    }
}

fn read<'j>(
    env: &mut JNIEnv<'j>,
    url: &str,
    max_bytes: usize,
    read_timeout_ms: i32,
    slot: &mut Option<Obj<'j>>,
    active: &impl Fn() -> bool,
) -> Result<Option<(JByteArray<'j>, i32)>> {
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
    if !active() {
        return Ok(None);
    }
    let status = env
        .call_method(&*connection, "getResponseCode", "()I", &[])?
        .i()?;
    if status != 200 || !active() {
        return Ok(None);
    }
    let length = env
        .call_method(&*connection, "getContentLength", "()I", &[])?
        .i()?;
    let input = env
        .call_method(
            &*connection,
            "getInputStream",
            "()Ljava/io/InputStream;",
            &[],
        )?
        .l()?;
    // Read straight into the array BitmapFactory will use. A second full
    // copy of a wallpaper can otherwise keep another 16 MiB live at decode.
    let mut bounds = Bounds::new(max_bytes, length);
    let mut bytes = env.new_byte_array(bounds.capacity)?;
    let complete = loop {
        let Some(count) = bounds.next_read(active()) else {
            break false;
        };
        let capacity = bounds.capacity;
        let n = env
            .call_method(
                &input,
                "read",
                "([BII)I",
                &[(&bytes).into(), bounds.size.into(), count.into()],
            )?
            .i()?;
        if n == -1 {
            break active();
        }
        if !bounds.append(n) {
            break false;
        }
        if bounds.capacity > capacity {
            // Cancellation during a blocking read must also skip the array copy.
            if !active() {
                break false;
            }
            let larger = env
                .call_static_method(
                    "java/util/Arrays",
                    "copyOf",
                    "([BI)[B",
                    &[(&bytes).into(), bounds.capacity.into()],
                )?
                .l()?;
            env.delete_local_ref(bytes)?;
            bytes = JByteArray::from(larger);
        }
    };
    env.call_method(&input, "close", "()V", &[])?;
    Ok(complete.then_some((bytes, bounds.size)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_length_is_only_a_hint_and_the_limit_requires_eof() {
        let limit = 16 * 1024 * 1024;
        for length in [-1, 0, 1, 42, limit, limit + 1, i32::MAX] {
            let mut bounds = Bounds::new(limit as usize, length);
            assert!(bounds.capacity <= 1024 * 1024 + 1);
            while bounds.size < limit {
                let count = (bounds.capacity - bounds.size).min(limit - bounds.size);
                assert!(bounds.append(count));
                assert!(bounds.capacity > bounds.size && bounds.capacity <= limit + 1);
            }
            assert_eq!(bounds.size, limit);
            assert!(!bounds.append(1));
        }
        assert!(!Bounds::new(0, -1).append(1));
    }

    #[test]
    fn cancellation_stops_reads_even_with_unused_capacity() {
        let mut bounds = Bounds::new(16 * 1024 * 1024, 1024 * 1024);
        assert_eq!(bounds.next_read(true), Some(MAX_CHUNK));
        assert!(bounds.append(1024));
        assert_eq!(bounds.next_read(false), None);
        let mut exact = Bounds::new(123, 123);
        assert!(exact.append(123));
        assert_eq!(exact.next_read(true), Some(1));
        assert_eq!(exact.next_read(false), None);
    }

    #[test]
    fn short_reads_keep_the_valid_prefix_and_reject_stalled_streams() {
        let mut bounds = Bounds::new(256 * 1024, 400);
        assert!(bounds.append(173));
        assert!(bounds.append(227));
        assert_eq!((bounds.size, bounds.capacity), (400, 401));
        assert!(!bounds.append(0));
        assert!(!bounds.append(2));
        assert!(bounds.append(1));
        assert_eq!(bounds.size, 401);
        assert!(bounds.capacity > bounds.size);
    }

    #[test]
    fn text_replies_use_only_the_received_prefix_and_replace_invalid_utf8() {
        let bytes = "Tartu °ignored".as_bytes().to_vec();
        let ptr = bytes.as_ptr();
        let text = decode_text(bytes, "Tartu °".len());
        assert_eq!(text, "Tartu °");
        assert_eq!(text.as_ptr(), ptr);
        assert_eq!(decode_text(vec![b'a', 0xC3, 0xA4], 2), "a\u{fffd}");
    }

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
        assert!(image_host(
            "https://images.unsplash.com/photo-1?w=2000&q=99"
        ));
        assert!(image_host("https://images.pexels.com/photos/1/a.jpeg"));
        assert!(!image_host("https://images.pexels.com.example.com/a.jpg"));
        assert!(!image_host("https://images.unsplash.com:8443/a.jpg"));
        assert!(!image_host("https://user@images.unsplash.com/a.jpg"));
        assert!(!image_host("http://images.unsplash.com/a.jpg"));
        assert!(!image_host("https://pilves.github.io/a.jpg"));
        assert!(https("https://example.com/a.jpg"));
        assert!(!https("HTTP://example.com/a.jpg"));
    }
}
