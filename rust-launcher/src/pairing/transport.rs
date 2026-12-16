//! A single attempt on this device. Both sockets use an IPv4 loopback
//! address constructed here, regardless of which interface Android reports.
//! Discovery supplies only ports, which are untrusted: a LAN record that
//! names this device's address passes too.
use super::{auth, identity::Identity, wire};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme, StreamOwned,
    client::{
        Resumption,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    crypto::{CryptoProvider, verify_tls13_signature},
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    version::TLS13,
};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;

// Android's existing pairing exchange uses classical TLS 1.3. Keep the
// ring provider local to the Full-only client, including 32-bit Android.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

// Android's pairing server presents a self-issued certificate. It is
// authenticated by SPAKE2 over the TLS exporter instead of web PKI. This
// verifier is private to the loopback client. Keep TLS proof of key possession.
#[derive(Debug)]
struct LocalPairing;
impl ServerCertVerifier for LocalPairing {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if *name != ServerName::from(LOCAL) || leaf.is_empty() {
            return Err(Error::General("local pairing required".into()));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            msg,
            cert,
            sig,
            &provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

// A socket timeout alone allows a peer sending one byte at a time to keep
// the receiver alive. Share an absolute deadline across both handshakes.
struct Socket {
    inner: TcpStream,
    until: Instant,
}
fn remaining(until: Instant) -> io::Result<Duration> {
    until
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}
impl Socket {
    fn connect(port: u16, until: Instant) -> io::Result<Self> {
        let address = SocketAddr::from((LOCAL, port));
        let timeout = remaining(until)?.min(Duration::from_secs(2));
        let inner = TcpStream::connect_timeout(&address, timeout)?;
        inner.set_nodelay(true)?;
        Ok(Self { inner, until })
    }
}
impl Read for Socket {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        self.inner.set_read_timeout(Some(remaining(self.until)?))?;
        self.inner.read(data)
    }
}
impl Write for Socket {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.inner.set_write_timeout(Some(remaining(self.until)?))?;
        self.inner.write(data)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(super) struct Paired {
    config: Arc<ClientConfig>,
    until: Instant,
}

fn config(
    certificate: Vec<u8>,
    mut private: Zeroizing<Vec<u8>>,
) -> Result<Arc<ClientConfig>, Error> {
    let key = PrivatePkcs8KeyDer::from(std::mem::take(&mut *private));
    let mut config = ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_protocol_versions(&[&TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LocalPairing))
        .with_client_auth_cert(vec![certificate.into()], key.into())?;
    config.resumption = Resumption::disabled();
    Ok(Arc::new(config))
}

fn tls(
    config: &Arc<ClientConfig>,
    mut socket: Socket,
) -> Option<StreamOwned<ClientConnection, Socket>> {
    let mut conn = ClientConnection::new(config.clone(), ServerName::from(LOCAL)).ok()?;
    conn.complete_io(&mut socket).ok()?;
    Some(StreamOwned::new(conn, socket))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Code,
    Connection,
}

pub(super) fn pair(
    identity: Identity,
    code: &[u8; 6],
    port: u16,
    until: Instant,
) -> Result<Paired, Failure> {
    let config = config(identity.certificate, identity.private).map_err(|_| Failure::Connection)?;
    let socket = Socket::connect(port, until).map_err(|_| Failure::Connection)?;
    let mut stream = tls(&config, socket).ok_or(Failure::Connection)?;
    let mut exporter = Zeroizing::new([0u8; 64]);
    stream
        .conn
        .export_keying_material(&mut *exporter, b"adb-label\0", None)
        .map_err(|_| Failure::Connection)?;
    let exchange = auth::Exchange::new(code, &exporter).ok_or(Failure::Connection)?;
    let peer =
        wire::exchange(&mut stream, 0, &exchange.message).map_err(|_| Failure::Connection)?;
    let key = exchange
        .finish(peer.try_into().map_err(|_| Failure::Code)?)
        .ok_or(Failure::Code)?;
    let (sealed, reply) = key.seal(&identity.public).ok_or(Failure::Connection)?;
    let mut peer = wire::exchange(&mut stream, 1, &sealed).map_err(|_| Failure::Code)?;
    if !reply.accepts(&mut peer) {
        return Err(Failure::Code);
    }
    Ok(Paired { config, until })
}

impl Paired {
    pub fn grant(self, ports: &[u16], command: &[u8]) -> bool {
        // A stale local announcement may coexist with the current one.
        // Retry only before connecting. Never repeat the grant request.
        let Some(mut socket) = ports
            .iter()
            .find_map(|&port| Socket::connect(port, self.until).ok())
        else {
            return false;
        };
        if wire::request_tls(&mut socket).is_err() {
            return false;
        }
        tls(&self.config, socket)
            .is_some_and(|mut stream| wire::grant(&mut stream, command).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Generate a throwaway fixture in memory. Keep keys out of both source
    // control and the filesystem. The two endpoints never open a socket.
    #[test]
    fn client_and_server_agree_on_tls_exporter() {
        use rustls::{ServerConfig, ServerConnection};
        use std::process::{Command, Stdio};
        fn openssl(args: &[&str], input: &[u8]) -> Zeroizing<Vec<u8>> {
            let mut child = Command::new("openssl")
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("install openssl for Full host tests");
            child.stdin.take().unwrap().write_all(input).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success());
            Zeroizing::new(out.stdout)
        }
        let pem = openssl(
            &[
                "genpkey",
                "-algorithm",
                "RSA",
                "-pkeyopt",
                "rsa_keygen_bits:2048",
            ],
            b"",
        );
        let private = openssl(&["pkcs8", "-topk8", "-nocrypt", "-outform", "DER"], &pem);
        let public = openssl(&["pkey", "-pubout", "-outform", "DER"], &pem);
        let cert = super::super::identity::certificate(&public, &private).unwrap();
        let server_config = ServerConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(&[&TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.clone().into()],
                PrivatePkcs8KeyDer::from(private.to_vec()).into(),
            )
            .unwrap();
        let mut server = ServerConnection::new(Arc::new(server_config)).unwrap();
        let mut client =
            ClientConnection::new(config(cert, private).unwrap(), ServerName::from(LOCAL)).unwrap();
        for _ in 0..10 {
            let mut flight = vec![];
            client.write_tls(&mut flight).unwrap();
            server.read_tls(&mut flight.as_slice()).unwrap();
            server.process_new_packets().unwrap();
            flight.clear();
            server.write_tls(&mut flight).unwrap();
            client.read_tls(&mut flight.as_slice()).unwrap();
            client.process_new_packets().unwrap();
            if !client.is_handshaking() && !server.is_handshaking() {
                break;
            }
        }
        let label = b"adb-label\0";
        let a = client.export_keying_material([0; 64], label, None).unwrap();
        let b = server.export_keying_material([0; 64], label, None).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, [0; 64]);
    }

    #[test]
    fn refuses_wan_names_empty_certs_and_expired_attempts() {
        let cert = CertificateDer::from(vec![1]);
        let remote = ServerName::try_from("example.invalid").unwrap();
        assert!(
            LocalPairing
                .verify_server_cert(&cert, &[], &remote, &[], UnixTime::now())
                .is_err()
        );
        assert!(
            LocalPairing
                .verify_server_cert(
                    &CertificateDer::from(vec![]),
                    &[],
                    &ServerName::from(LOCAL),
                    &[],
                    UnixTime::now()
                )
                .is_err()
        );
        assert!(remaining(Instant::now() - Duration::from_secs(1)).is_err());
    }
}
