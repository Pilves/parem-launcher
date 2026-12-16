//! Only the two exchanges needed for this app's grayscale setup. The
//! permission is a compile-time constant and the package is this app's own
//! id, limited to Parem ids. A notification cannot supply a command,
//! package name or permission.
use std::io::{self, ErrorKind::InvalidData, Read, Write};

const PARENT: &str = "com.parem.launcher";
const MAX: u32 = 256 * 1024;
const LOCAL_ID: u32 = 1;

/// The service string for this install's own grant. Release, debug and Cargo
/// builds differ only by a suffix. Refuse anything else, so the shell line
/// holds no character other than letters, digits, dots and underscores.
pub(super) fn grant_command(package: &str) -> Option<Vec<u8>> {
    let suffix = package.strip_prefix(PARENT)?;
    let safe = suffix.is_empty()
        || suffix.len() > 1
            && suffix.starts_with('.')
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'_');
    safe.then(|| {
        format!("shell:pm grant {package} android.permission.WRITE_SECURE_SETTINGS\0").into_bytes()
    })
}

pub(super) fn exchange(
    stream: &mut (impl Read + Write),
    kind: u8,
    data: &[u8],
) -> io::Result<Vec<u8>> {
    let len = (data.len() as u32).to_be_bytes();
    let header = [1, kind, len[0], len[1], len[2], len[3]];
    stream.write_all(&header)?;
    stream.write_all(data)?;
    stream.flush()?;
    // Both SPAKE2 messages have a fixed size, as do both sealed PeerInfos.
    // Never allocate based on a length supplied by a service.
    let mut reply = [0; 6];
    stream.read_exact(&mut reply)?;
    if reply != header {
        return Err(InvalidData.into());
    }
    let mut body = vec![0; data.len()];
    stream.read_exact(&mut body)?;
    Ok(body)
}

fn send(
    stream: &mut impl Write,
    kind: &[u8; 4],
    first: u32,
    second: u32,
    payload: &[u8],
) -> io::Result<()> {
    let id = u32::from_le_bytes(*kind);
    let sum = payload.iter().map(|&byte| u32::from(byte)).sum();
    let mut header = [0; 24];
    for (field, slot) in [id, first, second, payload.len() as u32, sum, !id]
        .into_iter()
        .zip(header.chunks_exact_mut(4))
    {
        slot.copy_from_slice(&field.to_le_bytes());
    }
    stream.write_all(&header)?;
    stream.write_all(payload)?;
    stream.flush()
}

struct Header {
    kind: [u8; 4],
    remote: u32,
    local: u32,
}

fn receive(stream: &mut impl Read) -> io::Result<Header> {
    let mut header = [0; 24];
    stream.read_exact(&mut header)?;
    let word = |pos| {
        u32::from_le_bytes([
            header[pos],
            header[pos + 1],
            header[pos + 2],
            header[pos + 3],
        ])
    };
    let size = word(12);
    if word(0) != !word(20) || size > MAX {
        return Err(InvalidData.into());
    }
    // Output is neither shown nor logged. The launcher checks its permission
    // directly with Android, even if the device reports a successful close.
    let skipped = io::copy(&mut stream.take(size.into()), &mut io::sink())?;
    if skipped != u64::from(size) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(Header {
        kind: word(0).to_le_bytes(),
        remote: word(4),
        local: word(8),
    })
}

pub(super) fn request_tls(stream: &mut (impl Read + Write)) -> io::Result<()> {
    send(stream, b"CNXN", 0x01000001, MAX, b"host::")?;
    let response = receive(stream)?;
    if response.kind != *b"STLS" || response.remote != 0x01000000 {
        return Err(InvalidData.into());
    }
    send(stream, b"STLS", 0x01000000, 0, b"")
}

pub(super) fn grant(stream: &mut (impl Read + Write), command: &[u8]) -> io::Result<()> {
    if receive(stream)?.kind != *b"CNXN" {
        return Err(InvalidData.into());
    }
    send(stream, b"OPEN", LOCAL_ID, 0, command)?;
    let mut remote = None;
    for _ in 0..32 {
        let reply = receive(stream)?;
        if reply.local != LOCAL_ID || remote.is_some_and(|id| id != reply.remote) {
            return Err(InvalidData.into());
        }
        match &reply.kind {
            b"OKAY" if remote.is_none() && reply.remote != 0 => remote = Some(reply.remote),
            b"WRTE" if remote.is_some() => send(stream, b"OKAY", LOCAL_ID, reply.remote, b"")?,
            b"CLSE" if remote.is_some() => return Ok(()),
            _ => return Err(InvalidData.into()),
        }
    }
    Err(InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[derive(Default)]
    struct Fake {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Fake {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            self.input.read(to)
        }
    }
    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.output.write(data)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn only_a_fixed_record_type_and_size_are_accepted() {
        let mut fake = Fake::default();
        for header in [
            [1, 0, 0, 0, 0, 32],
            [2, 0, 0, 0, 0, 32],
            [1, 1, 0, 0, 0, 32],
            [1, 0, 255, 255, 255, 255],
        ] {
            fake.input = Cursor::new([header.as_slice(), &[0u8; 32]].concat());
            assert_eq!(
                exchange(&mut fake, 0, &[0; 32]).is_ok(),
                header == [1, 0, 0, 0, 0, 32]
            );
        }
    }
    #[test]
    fn transport_requires_tls_and_caps_lengths() {
        let mut fake = Fake::default();
        send(fake.input.get_mut(), b"CNXN", 1, 0, b"").unwrap();
        assert!(request_tls(&mut fake).is_err());
        assert_eq!(&fake.output[..4], b"CNXN");
        let mut bytes = fake.input.into_inner();
        bytes[12..16].copy_from_slice(&(MAX + 1).to_le_bytes());
        assert!(receive(&mut &bytes[..]).is_err());
        bytes[12..16].fill(0);
        bytes[20] ^= 1;
        assert!(receive(&mut &bytes[..]).is_err());
    }
    #[test]
    fn the_grant_names_only_a_parem_package() {
        for package in [
            "com.parem.launcher",
            "com.parem.launcher.debug",
            "com.parem.launcher.rust",
        ] {
            let expected =
                format!("shell:pm grant {package} android.permission.WRITE_SECURE_SETTINGS\0");
            assert_eq!(grant_command(package).unwrap(), expected.as_bytes());
        }
        for bad in [
            "",
            "com.parem",
            "com.parem.launcherx",
            "com.parem.launcher.",
            "org.example.app",
            "com.parem.launcher.debug android.permission.READ_LOGS",
            "com.parem.launcher.debug;reboot",
            "com.parem.launcher.debug\0",
            "com.parem.launcher.dèbug",
        ] {
            assert!(grant_command(bad).is_none(), "{bad:?}");
        }
    }
    #[test]
    fn only_the_launcher_permission_is_requested_once() {
        let mut fake = Fake::default();
        let reply = fake.input.get_mut();
        send(reply, b"CNXN", 0, 0, b"device::").unwrap();
        send(reply, b"OKAY", 73, 1, b"").unwrap();
        send(reply, b"WRTE", 73, 1, b"output").unwrap();
        send(reply, b"CLSE", 73, 1, b"").unwrap();
        let expected = grant_command("com.parem.launcher").unwrap();
        grant(&mut fake, &expected).unwrap();
        assert_eq!(&fake.output[..4], b"OPEN");
        assert_eq!(&fake.output[24..24 + expected.len()], expected);
        assert_eq!(
            &fake.output[24 + expected.len()..28 + expected.len()],
            b"OKAY"
        );
        assert_eq!(fake.output.len(), 48 + expected.len());
    }
}
